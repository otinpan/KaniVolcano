use anyhow::{ensure, Context, Result};
use cgmath::{vec2, vec3, InnerSpace};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;

use super::vertex::{
    DebugLineVertex, Lit3DVertex, Mesh3DVertex, SkyboxVertex, SourceVertex, Ui2DVertex,
    SkinnedVertex, SkinInfluence,
};

use crate::{
    MorphVertexData,
};

use kani_volcano_animation::{
    ModelPrimitive, PrimitiveTopology,
};

#[derive(Clone, Debug)]
pub struct SourceMesh {
    pub vertices: Vec<SourceVertex>,
    pub indices: Vec<u32>,
    pub topology: SourceTopology, // to distingish primitive line when to_debugline_data
}

#[derive(Clone, Debug)]
pub enum SourceTopology {
    TriangleList,
    LineList,
}

impl SourceMesh {
    pub fn to_mesh3d_data(&self) -> MeshData<Mesh3DVertex> {
        MeshData {
            vertices: self.vertices.iter().map(Mesh3DVertex::from).collect(),
            indices: self.indices.clone(),
        }
    }

    pub fn to_debugline_data(&self) -> MeshData<DebugLineVertex> {
        let indices = match self.topology {
            SourceTopology::TriangleList => triangle_indices_to_line_indices(&self.indices),
            SourceTopology::LineList => self.indices.clone(),
        };

        MeshData {
            vertices: self.vertices.iter().map(DebugLineVertex::from).collect(),
            indices,
        }
    }

    pub fn to_lit3d_data(&self) -> MeshData<Lit3DVertex> {
        let mut vertices: Vec<_> = self.vertices.iter().map(Lit3DVertex::from).collect();
        if matches!(self.topology, SourceTopology::TriangleList)
            && self.vertices.iter().any(|vertex| vertex.tangent.is_none())
        {
            // Accumulate triangle tangents once, then orthogonalize per vertex.
            let mut tangents = vec![vec3(0.0, 0.0, 0.0); vertices.len()];
            let mut bitangents = tangents.clone();
            for triangle in self.indices.chunks_exact(3) {
                let [a, b, c] = [triangle[0] as usize, triangle[1] as usize, triangle[2] as usize];
                let (Some(v0), Some(v1), Some(v2)) =
                    (vertices.get(a), vertices.get(b), vertices.get(c)) else { continue; };
                let e1 = v1.pos - v0.pos;
                let e2 = v2.pos - v0.pos;
                let uv1 = v1.tex_coord - v0.tex_coord;
                let uv2 = v2.tex_coord - v0.tex_coord;
                let determinant = uv1.x * uv2.y - uv1.y * uv2.x;
                if !determinant.is_finite() || determinant.abs() < 1e-8 { continue; }
                let tangent = (e1 * uv2.y - e2 * uv1.y) / determinant;
                let bitangent = (e2 * uv1.x - e1 * uv2.x) / determinant;
                for index in [a, b, c] {
                    tangents[index] += tangent;
                    bitangents[index] += bitangent;
                }
            }
            for (i, vertex) in vertices.iter_mut().enumerate() {
                if self.vertices[i].tangent.is_some() { continue; }
                let normal_length = vertex.normal.magnitude2();
                if !normal_length.is_finite() || normal_length < 1e-12 { continue; }
                let normal = vertex.normal / normal_length.sqrt();
                let tangent = tangents[i] - normal * normal.dot(tangents[i]);
                let length = tangent.magnitude2();
                if !length.is_finite() || length < 1e-12 { continue; }
                let tangent = tangent / length.sqrt();
                let sign = if normal.cross(tangent).dot(bitangents[i]) < 0.0 { -1.0 } else { 1.0 };
                vertex.tangent = [tangent.x, tangent.y, tangent.z, sign];
            }
        }
        MeshData {
            vertices,
            indices: self.indices.clone(),
        }
    }

    pub fn to_ui2d_data(&self) -> MeshData<Ui2DVertex> {
        MeshData {
            vertices: self.vertices.iter().map(Ui2DVertex::from).collect(),
            indices: self.indices.clone(),
        }
    }

    pub fn to_skybox_data(&self) -> MeshData<SkyboxVertex> {
        MeshData {
            vertices: self.vertices.iter().map(SkyboxVertex::from).collect(),
            indices: self.indices.clone(),
        }
    }

    pub fn to_skinned_data(&self) -> Result<MeshData<SkinnedVertex>> {
        // Reuse Lit3D conversion, including tangent generation for normal maps.
        let data = self.to_lit3d_data();
        let vertices = data.vertices.into_iter().zip(&self.vertices)
            .enumerate().map(|(i, (vertex, source))| {
                let skin = source.skin.with_context(|| format!("Vertex {i} has no skin data"))?;
                Ok(SkinnedVertex {
                    pos: vertex.pos,
                    color: vertex.color,
                    tex_coord: vertex.tex_coord,
                    normal: vertex.normal,
                    tangent: vertex.tangent,
                    joints: skin.joints,
                    weights: skin.weights,
                })
            }).collect::<Result<Vec<_>>>()?;
        Ok(MeshData { vertices, indices: data.indices })
    }
}

fn triangle_indices_to_line_indices(indices: &[u32]) -> Vec<u32> {
    let mut line_indices = Vec::with_capacity(indices.len() * 2);

    for triangle in indices.chunks_exact(3) {
        let a = triangle[0];
        let b = triangle[1];
        let c = triangle[2];

        line_indices.extend_from_slice(&[a, b, b, c, c, a]);
    }

    line_indices
}

#[derive(Clone, Debug)]
pub struct MeshData<V> {
    pub vertices: Vec<V>,
    pub indices: Vec<u32>,
}

/// Converts a triangle primitive, preserving optional joint/weight data.
/// Missing normals generate flat-shaded faces; absent UVs default to zero.
/// Morph deltas are target-major, in output vertex order, with absent attributes zero-filled.
pub fn gltf_primitive_to_source(primitive: &ModelPrimitive) -> Result<(SourceMesh, Vec<MorphVertexData>)> {
    ensure!(
        matches!(primitive.topology, PrimitiveTopology::Triangles),
        "Only triangle primitives are currently supported"
    );
    let vertex_count = primitive.positions.len();
    ensure!(vertex_count > 0, "Primitive has no positions");
    for target in &primitive.targets {
        for deltas in [&target.positions, &target.normals, &target.tangents].into_iter().flatten() {
            ensure!(deltas.len() == vertex_count, "Morph attribute count must match position count");
        }
    }
    let skin_data = match (&primitive.joints, &primitive.weights) {
        (None, None) => None,
        (Some(joints), Some(weights)) => {
            ensure!(joints.len() == vertex_count, "Joint count must match position count");
            ensure!(weights.len() == vertex_count, "Weight count must match position count");
            Some((joints, weights))
        }
        _ => anyhow::bail!("Joint and weight attributes must be provided together"),
    };
    if let Some(normals) = &primitive.normal {
        ensure!(normals.len() == vertex_count, "Normal count must match position count");
    }
    if let Some(uvs) = &primitive.tex_coord {
        ensure!(uvs.len() == vertex_count, "UV count must match position count");
    }
    if let Some(tangents) = &primitive.tangents {
        ensure!(tangents.len() == vertex_count, "Tangent count must match position count");
    }

    let mut indices = match &primitive.indices {
        Some(indices) => indices.clone(),
        None => {
            let count = u32::try_from(vertex_count)
                .context("Too many vertices for u32 indices")?;
            (0..count).collect()
        }
    };
    ensure!(
        !indices.is_empty() && indices.len() % 3 == 0,
        "Triangle index count must be a nonzero multiple of 3"
    );
    ensure!(
        indices.iter().all(|&index| (index as usize) < vertex_count),
        "Index references a nonexistent vertex"
    );

    let mut vertices = primitive.positions.iter().enumerate().map(|(i, position)| {
        let skin = if let Some((joints, weights)) = skin_data {
            let weights = weights[i];
            ensure!(weights.iter().all(|w| w.is_finite() && *w >= 0.0),
                "Vertex {i} has invalid skin weights");
            let sum: f32 = weights.iter().sum();
            ensure!(sum.is_finite() && sum > 0.0, "Vertex {i} has invalid skin weight sum");
            Some(SkinInfluence { joints: joints[i], weights: weights.map(|w| w / sum) })
        } else {
            None
        };
        let normal = primitive.normal.as_ref().map_or([0.0; 3], |normals| normals[i]);
        let uv = primitive.tex_coord.as_ref().map_or([0.0, 0.0], |uvs| uvs[i]);
        Ok(SourceVertex {
            pos: vec3(position[0], position[1], position[2]),
            normal: vec3(normal[0], normal[1], normal[2]),
            tex_coord: vec2(uv[0], uv[1]),
            color: vec3(1.0, 1.0, 1.0),
            tangent: primitive.tangents.as_ref().map(|tangents| tangents[i]),
            skin,
        })
    }).collect::<Result<Vec<_>>>()?;

    if primitive.normal.is_none() {
        u32::try_from(indices.len()).context("Too many flat-shaded vertices")?;
        let mut flat_vertices = Vec::with_capacity(indices.len());
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] = [vertices[triangle[0] as usize], vertices[triangle[1] as usize], vertices[triangle[2] as usize]];
            let normal = (b.pos - a.pos).cross(c.pos - a.pos);
            let length = normal.magnitude2();
            let normal = if length.is_finite() && length > 0.0 {
                normal / length.sqrt()
            } else {
                vec3(0.0, 0.0, 1.0) // Degenerate triangles have no defined normal.
            };
            for mut vertex in [a, b, c] {
                vertex.normal = normal;
                vertex.tangent = None; // Recompute against the generated face normal.
                flat_vertices.push(vertex);
            }
        }
        vertices = flat_vertices;
    }

    // Convert morph targets into GPU-ready, target-major vertex data.
    // Preserve the base vertex order, duplicate deltas as needed, and fill missing attributes with zeros.
    // allocate Vec memory (vertices*targets)
    let mut morph_data = Vec::with_capacity(vertices.len().checked_mul(primitive.targets.len())
        .context("Too many morph vertices")?);
    for target in &primitive.targets {
        for output_index in 0..vertices.len() {
            // Preserve the original indices until all targets have been expanded.
            let index = if primitive.normal.is_none() { indices[output_index] as usize } else { output_index };
            let delta = |values: &Option<Vec<[f32; 3]>>| {
                let [x, y, z] = values.as_ref().map_or([0.0; 3], |values| values[index]);
                [x, y, z, 0.0]
            };
            morph_data.push(MorphVertexData {
                position: delta(&target.positions),
                normal: delta(&target.normals),
                tangent: delta(&target.tangents),
            });
        }
    }
    if primitive.normal.is_none() {
        indices.clear();
        indices.extend(0..vertices.len() as u32);
    }

    Ok((SourceMesh {
        vertices,
        indices,
        topology: SourceTopology::TriangleList,
    }, morph_data))
}

pub fn load_model_source(file_path: &str) -> Result<SourceMesh> {
    let mut reader = BufReader::new(File::open(file_path)?);

    let (models, _) = tobj::load_obj_buf(
        &mut reader,
        &tobj::LoadOptions {
            triangulate: true,
            single_index: true,
            ..Default::default()
        },
        |_| Ok(Default::default()),
    )?;

    let mut unique_vertices = HashMap::new();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for model in &models {
        let mesh = &model.mesh;

        for index in &mesh.indices {
            let i = *index as usize;

            let pos_offset = 3 * i;
            let tex_coord_offset = 2 * i;
            let normal_offset = 3 * i;

            let tex_coord = if mesh.texcoords.is_empty() {
                vec2(0.0, 0.0)
            } else {
                vec2(
                    mesh.texcoords[tex_coord_offset],
                    1.0 - mesh.texcoords[tex_coord_offset + 1],
                )
            };

            let normal = if mesh.normals.is_empty() {
                vec3(0.0, 0.0, 1.0)
            } else {
                vec3(
                    mesh.normals[normal_offset],
                    mesh.normals[normal_offset + 1],
                    mesh.normals[normal_offset + 2],
                )
            };

            let vertex = SourceVertex {
                pos: vec3(
                    mesh.positions[pos_offset],
                    mesh.positions[pos_offset + 1],
                    mesh.positions[pos_offset + 2],
                ),
                color: vec3(1.0, 1.0, 1.0),
                tex_coord,
                normal,
                tangent: None,
                skin: None,
            };

            if let Some(index) = unique_vertices.get(&vertex) {
                indices.push(*index as u32);
            } else {
                let index = vertices.len();
                unique_vertices.insert(vertex, index);
                vertices.push(vertex);
                indices.push(index as u32);
            }
        }
    }

    Ok(SourceMesh {
        vertices,
        indices,
        topology: SourceTopology::TriangleList,
    })
}

#[cfg(test)]
mod tests {
    use crate::model::SourceTopology::TriangleList;

    use super::*;
    use cgmath::{vec2, vec3};

    #[test]
    fn morph_deltas_follow_vertex_order_and_zero_fill_missing_attributes() {
        let mut primitive = ModelPrimitive {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            indices: Some(vec![0, 1, 2, 0, 2, 3]),
            targets: vec![kani_volcano_animation::ModelMorphTarget {
                positions: Some((0..4).map(|i| [i as f32, 0.0, 0.0]).collect()),
                ..Default::default()
            }, kani_volcano_animation::ModelMorphTarget {
                normals: Some(vec![[0.0, 0.5, 0.0]; 4]),
                tangents: Some(vec![[0.25, 0.0, 0.0]; 4]),
                ..Default::default()
            }],
            ..Default::default()
        };
        for normal in [None, Some(vec![[0.0, 0.0, 1.0]; 4])] {
            primitive.normal = normal;
            let order = if primitive.normal.is_none() { vec![0, 1, 2, 0, 2, 3] } else { vec![0, 1, 2, 3] };
            let (source, deltas) = gltf_primitive_to_source(&primitive).unwrap();
            assert_eq!(deltas.len(), source.vertices.len() * 2);
            for (i, original) in order.into_iter().enumerate() {
                assert_eq!(deltas[i].position, [original as f32, 0.0, 0.0, 0.0]);
                assert_eq!(deltas[i].normal, [0.0; 4]);
                assert_eq!(deltas[i].tangent, [0.0; 4]);
                let second = &deltas[source.vertices.len() + i];
                assert_eq!(second.position, [0.0; 4]);
                assert_eq!(second.normal, [0.0, 0.5, 0.0, 0.0]);
                assert_eq!(second.tangent, [0.25, 0.0, 0.0, 0.0]);
            }
        }
        primitive.targets[0].positions = Some(vec![]);
        assert!(gltf_primitive_to_source(&primitive).is_err());
        primitive.targets.clear();
        assert!(gltf_primitive_to_source(&primitive).unwrap().1.is_empty());
    }

    #[test]
    fn missing_normals_preserve_face_edges_and_skin_attributes() {
        let mut primitive = ModelPrimitive {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            indices: Some(vec![0, 1, 2, 0, 3, 1]),
            tex_coord: Some(vec![[0.25, 0.5]; 4]),
            joints: Some(vec![[2, 0, 0, 0]; 4]),
            weights: Some(vec![[1.0, 0.0, 0.0, 0.0]; 4]),
            ..Default::default()
        };
        let (source, _) = gltf_primitive_to_source(&primitive).unwrap();
        assert_eq!(source.indices, vec![0, 1, 2, 3, 4, 5]);
        let skinned = source.to_skinned_data().unwrap();
        for (i, vertex) in skinned.vertices.iter().enumerate() {
            assert_eq!(vertex.normal, if i < 3 { vec3(0.0, 0.0, 1.0) } else { vec3(0.0, 1.0, 0.0) });
            assert_eq!(vertex.tex_coord, vec2(0.25, 0.5));
            assert_eq!(vertex.joints, [2, 0, 0, 0]);
            assert_eq!(vertex.weights, [1.0, 0.0, 0.0, 0.0]);
        }
        primitive.indices = Some(vec![0, 0, 0]);
        assert!(gltf_primitive_to_source(&primitive).unwrap().0.vertices.iter()
            .all(|v| v.normal == vec3(0.0, 0.0, 1.0)));
        primitive.indices = Some(vec![0, 1, 99]);
        assert!(gltf_primitive_to_source(&primitive).is_err());
    }

    #[test]
    fn skinned_conversion_preserves_attributes_and_generates_tangents() {
        let primitive = ModelPrimitive {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normal: Some(vec![[0.0, 0.0, 1.0]; 3]),
            tex_coord: Some(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
            joints: Some(vec![[3, 2, 1, 0]; 3]),
            weights: Some(vec![[0.5, 0.25, 0.25, 0.0]; 3]),
            ..Default::default()
        };
        let (mut source, _) = gltf_primitive_to_source(&primitive).unwrap();
        source.vertices[1].tangent = Some([0.0, 1.0, 0.0, -1.0]);
        let data = source.to_skinned_data().unwrap();
        assert_eq!(data.indices, source.indices);
        assert_eq!(data.vertices.len(), source.vertices.len());
        for (vertex, original) in data.vertices.iter().zip(&source.vertices) {
            assert_eq!(vertex.pos, original.pos);
            assert_eq!(vertex.color, original.color);
            assert_eq!(vertex.tex_coord, original.tex_coord);
            assert_eq!(vertex.normal, original.normal);
            assert_eq!(vertex.joints, original.skin.unwrap().joints);
            assert_eq!(vertex.weights, original.skin.unwrap().weights);
        }
        assert_eq!(data.vertices[0].tangent, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(data.vertices[1].tangent, [0.0, 1.0, 0.0, -1.0]);
        source.vertices[1].skin = None;
        assert!(source.to_skinned_data().is_err());
    }

    #[test]
    fn gltf_skin_data_is_preserved_and_validated() {
        let mut primitive = ModelPrimitive {
            positions: vec![[0.0; 3]; 3],
            normal: Some(vec![[0.0, 0.0, 1.0]; 3]),
            ..Default::default()
        };
        assert!(gltf_primitive_to_source(&primitive).unwrap().0.vertices.iter().all(|v| v.skin.is_none()));
        primitive.joints = Some(vec![[3, 2, 1, 0]; 3]);
        assert!(gltf_primitive_to_source(&primitive).is_err());
        primitive.weights = Some(vec![[2.0, 1.0, 1.0, 0.0]; 3]);
        let (source, _) = gltf_primitive_to_source(&primitive).unwrap();
        for vertex in source.vertices {
            let skin = vertex.skin.unwrap();
            assert_eq!(skin.joints, [3, 2, 1, 0]);
            assert_eq!(skin.weights, [0.5, 0.25, 0.25, 0.0]);
        }
        for weights in [[0.0; 4], [-1.0, 1.0, 1.0, 1.0], [f32::NAN; 4], [f32::INFINITY; 4]] {
            primitive.weights = Some(vec![weights; 3]);
            assert!(gltf_primitive_to_source(&primitive).is_err());
        }
        primitive.weights = Some(vec![[1.0, 0.0, 0.0, 0.0]; 2]);
        assert!(gltf_primitive_to_source(&primitive).is_err());
        primitive.weights = Some(vec![[1.0, 0.0, 0.0, 0.0]; 3]);
        primitive.joints = Some(vec![[0; 4]; 2]);
        assert!(gltf_primitive_to_source(&primitive).is_err());
        primitive.joints = None;
        assert!(gltf_primitive_to_source(&primitive).is_err());
    }

    #[test]
    fn lit3d_generates_tangents_and_preserves_supplied_values() {
        let mut source = SourceMesh {
            vertices: vec![
                SourceVertex::new(vec3(0.0, 0.0, 0.0), vec3(1.0, 1.0, 1.0), vec2(0.0, 0.0), vec3(0.0, 0.0, 1.0), None, None),
                SourceVertex::new(vec3(1.0, 0.0, 0.0), vec3(1.0, 1.0, 1.0), vec2(1.0, 0.0), vec3(0.0, 0.0, 1.0), None, None),
                SourceVertex::new(vec3(0.0, 1.0, 0.0), vec3(1.0, 1.0, 1.0), vec2(0.0, 1.0), vec3(0.0, 0.0, 1.0), None, None),
            ],
            indices: vec![0, 1, 2],
            topology: TriangleList,
        };
        assert!(source.to_lit3d_data().vertices.iter().all(|v| v.tangent == [1.0, 0.0, 0.0, 1.0]));
        source.vertices[1].tex_coord.x = -1.0;
        assert!(source.to_lit3d_data().vertices.iter().all(|v| v.tangent == [-1.0, 0.0, 0.0, -1.0]));
        for vertex in &mut source.vertices { vertex.tex_coord = vec2(0.0, 0.0); }
        source.vertices[0].tangent = Some([0.0, 1.0, 0.0, -1.0]);
        let data = source.to_lit3d_data();
        assert_eq!(data.vertices[0].tangent, [0.0, 1.0, 0.0, -1.0]);
        assert_eq!(data.vertices[1].tangent, [0.0; 4]);
    }

    #[test]
    fn to_debugline_data_converts_triangle_indices_to_line_indices() {
        let source = SourceMesh {
            vertices: vec![
                SourceVertex::new(
                    vec3(0.0, 0.0, 0.0),
                    vec3(1.0, 1.0, 1.0),
                    vec2(0.0, 0.0),
                    vec3(0.0, 0.0, 1.0),
                    None,
                    None,
              ),
                SourceVertex::new(
                    vec3(1.0, 0.0, 0.0),
                    vec3(1.0, 1.0, 1.0),
                    vec2(1.0, 0.0),
                    vec3(0.0, 0.0, 1.0),
                    None,
                    None,
                ),
                SourceVertex::new(
                    vec3(0.0, 1.0, 0.0),
                    vec3(1.0, 1.0, 1.0),
                    vec2(0.0, 1.0),
                    vec3(0.0, 0.0, 1.0),
                    None,
                    None,
                ),
            ],
            indices: vec![0, 1, 2],
            topology: SourceTopology::TriangleList,
        };

        let mesh_data = source.to_debugline_data();

        assert_eq!(mesh_data.vertices.len(), 3);
        assert_eq!(mesh_data.indices, vec![0, 1, 1, 2, 2, 0]);
    }
}
