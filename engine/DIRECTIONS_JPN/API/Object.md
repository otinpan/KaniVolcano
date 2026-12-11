# Object API
ObjectAPIでは主に、画面に表示されるモデル、基本図形の生成を行います。これらの関数では、自動的に描画用のコンポーネント等が付与されます。

## 資産の参照管理

spawn時にmeshとMaterial内のtextureの参照数が増え、despawn時に減ります。同じtextureをMaterialの複数の欄で使っても、そのMaterialでは1参照として数えます。基本図形はGPU meshの作成待ちの間もtextureを保持します。

glTFモデルはロード時に依存mesh・textureを保持し、spawnしたインスタンスも必要な資産を保持します。返されたroot Entityを`despawn()`すると子孫も削除され、参照が解放されます。資産の自動解放は各資産の`auto_release`に従います。

## モデルの生成
ロードされたモデルを使用して、ワールドにモデルを生成します。  
#### モデルのロード
まずモデルをロードします。モデルのロードはAppのAPIである、`load_model()`で可能です。
```rust
unsafe{
    // load model from assets/models
    app.load_model(
        "viking_room_lit3d",
        "assets/models/viking_room.obj",
        PipelineKey::Lit3D,
        false,
    )?;

    app.load_model(
        "viking_room_mesh3d",
        "assets/models/viking_room.obj",
        PipelineKey::Mesh3D,
        true,
    )?;

    app.load_model(
        "viking_room_debug_line3d",
        "assets/models/viking_room.obj",
        PipelineKey::DebugLine3D,
        false,
    )?;

    app.load_model(
        "viking_room_transparent3d",
        "assets/models/viking_room.obj",
        PipelineKey::Transparent3D,
        true,
    )?;
}
```

`load_model()`では、モデルを使用する描画パイプラインを`PipelineKey`で指定します。
この値によって頂点レイアウトが決まり、モデルデータはその形式に合わせてMeshとして読み込まれます。

Meshには、頂点座標やインデックスなど、描画に必要な情報が含まれています。
描画時には、GPUメモリ上に登録されたMeshに対して描画命令が実行されます。

`auto_release`は、そのMeshへの最後の参照がなくなったときに、自動的にMeshを解放するかどうかを指定する値です。

#### モデルの作成
```rust
fn create_models(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let viking_texture=context.texture_asset_id("viking_room").ok();

    let viking_room_lit3d=context.spawn_model(
        "viking_room_lit3d",
        Transform { 
            position: vec3(-3.0,-1.0,1.0), 
            rotation: vec3(0.0,0.0,0.0),
            scale: vec3(1.0,1.0,1.0),
        },
        Material { 
            base_color: vec3(1.0,1.0,1.0).extend(1.0),
            base_color_texture: viking_texture,
            pipeline_key: PipelineKey::Lit3D,
            ..Material::default()
        }
    )?;

    let viking_room_mesh3d=context.spawn_model(
        "viking_room_mesh3d",
        Transform { 
            position: vec3(-3.0,1.0,1.0), 
            rotation: vec3(0.0,0.0,0.0), 
            scale: vec3(1.0,1.0,1.0),
        },
        Material { 
            base_color: vec3(1.0,1.0,1.0).extend(1.0),
            base_color_texture: viking_texture,
            pipeline_key: PipelineKey::Mesh3D,
            ..Material::default()
        }
    )?;

    let viking_room_debug_line3d=context.spawn_model(
        "viking_room_debug_line3d",
        Transform { 
            position: vec3(-3.0,1.0,-1.0), 
            rotation: vec3(0.0,0.0,0.0), 
            scale: vec3(1.0,1.0,1.0),
        },
        Material { 
            base_color: vec3(1.0,1.0,1.0).extend(1.0),
            base_color_texture: viking_texture,
            pipeline_key: PipelineKey::DebugLine3D,
            ..Material::default()
        }
    )?;

    let viking_room_transparent3d=context.spawn_model(
        "viking_room_transparent3d",
        Transform { 
            position: vec3(-3.0,-1.0,-1.0), 
            rotation: vec3(0.0,0.0,0.0), 
            scale: vec3(1.0,1.0,1.0),
        },
        Material { 
            base_color: vec3(1.0,1.0,1.0).extend(0.5),
            base_color_texture: viking_texture,
            pipeline_key: PipelineKey::Transparent3D,
            ..Material::default()
        }
    )?;
    Ok(())
}
```
![](../../../assets/tutorial_viking_rooms.png)

ここでは`SceneContext`を使っていますが、ObjectAPIを実装しているcontextならどれでも`spawn_model()`で、ロードしたモデルからモデルを作成できます。`spawn_model()`で作られたオブジェクトには
* `TransformComponent`
* `MeshRendererComponent`
* `VisibilityComponent`
* `TagsComponent`: ["Model", model_name]

のコンポーネントが付与されます。

#### glTf, glbモデルの作成

モデルを先にロードしてください。`spawn_gltf_model()`はroot Entityを返し、skin付きnodeには`SkinningComponent`を自動付与します。pipelineは通常meshなら`Pbr3D`、skin付きmeshなら`SkinnedPbr3D`を選択します。Materialを上書きした場合もpipelineは自動選択されます。再生方法は[Animation API](Animation.md)を参照してください。

```rust
fn create_models(&mut self, context: &mut SceneContext<'_>) -> Result<()> {
    let teacup=context.spawn_gltf_model(
        "teacup",
        Transform { 
            position: vec3(0.0,-5.0,0.0),
            rotation: vec3(45.0,0.0,0.0), 
            scale: vec3(2.0,2.0,2.0)
        },
        None,
    )?;

    let refrigerator = context.spawn_gltf_model(
        "refrigerator",
        Transform{
            position: vec3(0.0,-3.0,0.0),
            rotation: vec3(90.0,90.0,0.0),
            scale: vec3(1.0,1.0,1.0),
        },
        None,
    )?;
    
    let car=context.spawn_gltf_model(
        "car",
        Transform{
            position: vec3(0.0, 0.0,0.0),
            rotation: vec3(90.0,0.0,0.0),
            ..Default::default()
        },
        None,
    )?;

    let helmet=context.spawn_gltf_model(
        "helmet",
        Transform{
            position: vec3(0.0,5.0,0.0),
            rotation: vec3(90.0,0.0,0.0),
            ..Default::default()
        },
        None,
    )?;
    Ok(())
}
```
* 名前
* Transform
* Material

を引数で指定します。`Material`は指定しない場合は`None`とし、モデルで指定されているマテリアル情報を使用します。

![](../../../assets/gltf_models.png)

## 基本図形の生成
`spawn_triangle_3d()`のようなAPIで基本図形を描画できます。現段階ではこれらの基本図形を扱えます。
* Triangle: 三角形
* Rectangle: 四角形
* Cube: 立方体
* Circle: 円
* Polygon: 多角形
* Sphere: 球
* Line: 線分

### Triangle: 三角形の生成
```rust
fn create_triangles(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];
    for item in items{
        let triangle=context.spawn_triangle_3d(
            item.0+vec3(0.0,0.0,0.5), // vertex
            item.0+vec3(0.0,-0.5,-0.2), // vertex
            item.0+vec3(0.0,0.5,-0.2), // vertex
            item.1, // color
            item.2, // alpha
            None, // texture
            item.3, // PipelineKey
        );
    }
    Ok(())
}
```
![](../../../assets/tutorial_triangles.png)

### Rectangle: 四角形の生成

2D・3D矩形は共通のUV規約を使います。`PrimitiveShape::Rectangle`の`points[0..4]`には順に`(0,0)`、`(0,1)`、`(1,1)`、`(1,0)`を割り当てます。標準の正の幅・高さの2D矩形では、回転0で左上・左下・右下・右上に対応し、元画像と同じ向きになります。`update_primitive_mesh()`で再生成した場合も同じです。

```rust
fn create_rectangles(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];

    for item in items{
        let rectangle=context.spawn_rectangle_3d(
            item.0, // position
            0.6, // width
            0.6, // height
            vec3(0.0,0.0,0.0), // rotation
            item.1, // color
            item.2, // alpha
            None, //texture
            item.3, // PipelineKey
        );
    }

    Ok(())
}
```
![](../../../assets/tutorial_rectangles.png)


### Cube: 立方体の生成
```rust
fn create_cubes(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];

    for item in items{
        let cube=context.spawn_cube_3d(
            item.0, // position
            1.0, // length
            vec3(0.0,0.0,0.0), // rotation
            item.1, // color
            item.2, // alpha
            None, // texture
            item.3, // PipelineKey
        );
    }
    Ok(())
}
```

![](../../../assets/tutorial_cubes.png)

### Cuboid: 直方体の生成
```rust
fn create_cuboids(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),0.5,0.2,1.0,vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),0.2,0.5,1.0,vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),1.0,0.5,0.2,vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),0.5,1.0,0.2,vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];

    for item in items{
        let cuboid=context.spawn_cuboid_3d(
            item.0, // position
            item.1, // width
            item.2, // depth
            item.3, // height
            vec3(0.0,0.0,0.0), // rotation
            item.4, // color
            item.5, // alpha
            None, // texture
            item.6 // PipelineKey
        );
    }

    Ok(())
}
```

![](../../../assets/tutorial_cuboids.png)

### Circle: 円の生成
```rust
fn create_circles(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];
    
    for item in items{
        let circle=context.spawn_circle_3d(
            item.0, // position
            0.5, // radius
            32, // segments
            item.1, // color
            item.2, // alpha
            None, // texture
            item.3 // PipelineKey
        );
    }

    Ok(())
} 
```

![](../../../assets/tutorial_circles.png)

### Polygon: 多角形の生成
```rust
fn create_polygons(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];

    for item in items{
        let polygon=context.spawn_polygon_3d(
            vec![
                item.0 + vec3(0.0, -0.2, -0.1),
                item.0 + vec3(0.0, 0.2, -0.5),
                item.0 + vec3(0.0, 0.5, 0.0),
                item.0 + vec3(0.0, -0.2, 0.8),
                item.0 + vec3(0.0, -0.4, 0.9),
            ], // position counter clockwise
            item.1, // color
            item.2, // alpha
            None, // texture
            item.3 // PipelineKey
        );
    }
    Ok(())
}
```

![](../../../assets/tutorial_polygons.png)

### Sphere: 球の生成
```rust
fn create_spheres(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec3(-3.0,-1.0,1.0),vec3(1.0,0.0,0.0),1.0,PipelineKey::Lit3D),
        (vec3(-3.0,1.0,1.0),vec3(0.0,1.0,0.0),1.0,PipelineKey::Mesh3D),
        (vec3(-3.0,1.0,-1.0),vec3(1.0,1.0,1.0),1.0,PipelineKey::DebugLine3D),
        (vec3(-3.0,-1.0,-1.0),vec3(0.0,0.0,1.0),0.5,PipelineKey::Transparent3D),
    ];

    for item in items{
        let sphere=context.spawn_sphere_3d(
            item.0,
            1.0,
            32,
            32,
            item.1,
            item.2,
            None,
            item.3
        );
    }

    Ok(())
}
```

![](../../../assets/tutorial_spheres.png)

### Line: 線分の生成
```rust
fn create_lines(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let line_x=context.spawn_line_3d(
        vec3(-20.0,0.0,0.0),
        vec3(20.0,0.0,0.0),
        vec3(1.0,0.0,0.0),
        1.0
    );
    let line_y=context.spawn_line_3d(
        vec3(0.0,-20.0,0.0),
        vec3(0.0,20.0,0.0),
        vec3(0.0,1.0,0.0),
        1.0
    );
    let line_x=context.spawn_line_3d(
        vec3(0.0,0.0,-20.0),
        vec3(0.0,0.0,20.0),
        vec3(0.0,0.0,1.0),
        1.0
    );

    Ok(())
}
```

![](../../../assets/tutorial_lines.png)


## UIの描画
2Dの図形を一番手前に描画させることが出来ます。UI作成時に便利です。
* 三角形
* 四角形
* 円
* ポリゴン

```rust
fn create_2d_primitives(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let items=vec![
        (vec2(-0.5,0.5),vec3(1.0,0.0,0.0),1.0),
        (vec2(0.5,0.5),vec3(0.0,1.0,0.0),1.0),
        (vec2(0.5,-0.5),vec3(1.0,1.0,1.0),1.0),
        (vec2(-0.5,-0.5),vec3(0.0,0.0,1.0),0.5),
    ];

    let triangle=context.spawn_triangle_2d(
        items[0].0+vec2(0.0,0.3), // pos0
        items[0].0+vec2(-0.3,-0.3), // pos1
        items[0].0+vec2(0.3,-0.3), // pos2
        items[0].1, // color
        items[0].2, // alpha
        None, // texture
    );

    let rectangle=context.spawn_rectangle_2d(
        items[1].0, // position
        0.5, // width
        0.3, // height
        0.0, // rotation
        items[1].1, // color
        items[1].2, // alpha
        None, // texture
    );

    let circle=context.spawn_circle_2d(
        items[2].0, // position
        0.3, // radius
        32, // segments
        items[2].1, // color
        items[2].2, // alpha
        Some("viking_room"), // texture
    );

    let polygon=context.spawn_polygon_2d(
        vec![
            items[3].0+vec2(0.3,0.2),
            items[3].0+vec2(0.0,0.5),
            items[3].0+vec2(-0.5,0.1),
            items[3].0+vec2(-0.2,-0.3),
            items[3].0+vec2(0.1,-0.1),
        ], // points
        items[3].1, // color
        items[3].2, // alpha
        None, // texture
    );

    let line=context.spawn_line_2d(
        vec2(0.0,1.0), // edge
        vec2(0.0,-1.0), // edge
        vec3(1.0,1.0,1.0), // color
        0.005, // width
        1.0, // alpha
    );
    Ok(())
}
```

![](../../../assets/tutorial_2d_primitives.png)


## テキストの描画
### 2D
画面上にテキストを描画することが出来ます。
```rust
let hello_world=context.spawn_text_ui2d(
    "eng_font", // font name
    "Hello\nWorld", // text
    100.0, // font size
    100.0, // line height
    vec2(0.0,0.0), // position
    vec2(1.0,2.0), // scale
    0.0, // rotation
    vec3(1.0,1.0,0.0), // color
    0.5, // alpha
);

let ya=context.spawn_text_ui2d(
    "jpn_font",
    "やあ",
    100.0,
    100.0,
    vec2(0.5,0.5),
    vec2(1.0,2.0),
    0.0,
    vec3(1.0,0.0,1.0),
    1.0,
);
```

![](../../../assets/tutorial_font.png)

EntityにText Componentを付与することでも描画できます。
```rust
let font=context.font_asset_id("eng_font")?;

let hello_world=context.spawn();
context.add_component(
    hello_world,
    TransformComponent {
        transform: Transform {
            position: vec3(0.0, 0.0, 0.0),
            scale: vec3(1.0,2.0,0.0),
            ..Default::default()
        },
    },
)?;
context.add_component(
    hello_world,
    TextComponent{
        content: "Hello\nWorld".to_string(),
        font: font,
        font_size: 100.0,
        line_height: 100.0,
        color: vec3(1.0,1.0,0.0),
        alpha: 0.5,
        text_pipeline: TextPipeline::Ui2D,
    }
)?;
```

### 3D
3次元空間上にテキストを描画することが出来ます。
```rust
let hello_world=context.spawn_text_3d(
    "eng_font", // font name
    "Hello\nWorld", // text
    100.0, // font size
    100.0, // line height
    vec3(-5.0,1.0,-1.0), // position
    vec3(0.01,0.01,0.01), // scale (to match world coordinate)
    vec3(0.0,0.0,0.0), // rotation
    vec3(1.0,1.0,1.0), // color
    0.5, // alpha
);
```

![](../../../assets/tutorial_font3d.png)

```rust
let hello_kani_volcanoe=context.spawn_text_3d(
    "eng_font",
    "Hello\nKaniVolcano",
    48.0,
    60.0,
    vec3(-3.0,0.0,0.0),
    vec3(0.01,0.01,0.01),
    vec3(45.0,45.0,0.0),
    vec3(1.0,1.0,1.0),
    0.5,
);
```

![](../../../assets/tutorial_font3d_2.png)

## 描画順序
3Dに関しては、カメラとの位置関係から描画順序が決まります。対して、Ui2Dの図形やテキストは描画順序は指定する必要があります。描画順序を指定しないと、生成された順番に描画されてしまい、意図しない描画順序で表示されてしまいます。

```rust
context.set_draw_order(entity, order)?;
```

```rust
context.set_draw_order(background, -100)?;
context.set_draw_order(button, 10)?;
context.set_draw_order(popup, 100)?;
```

## Materialの指定

Materialのテクスチャ欄には`Option<TextureAssetId>`を指定します。`None`はそのテクスチャを使用しない指定です。変更は`set_material()`を使います。新しいtextureをretainしてから古い参照をreleaseするため、共有textureも安全に引き継げます。無効な資産やmeshと互換性のないpipelineはエラーになり、元のMaterialを維持します。

`MeshRendererComponent`などへの直接の可変アクセスは制限されています。glTFではrootではなく、`MeshRendererComponent`を持つprimitive Entityに対して変更します。

Materialはオブジェクト描画時の質感を決定します。
```rust
pub struct Material {
    pub base_color: Vector4<f32>,
    pub base_color_texture: Option<TextureAssetId>,
    pub metallic: f32,
    pub roughness: f32,
    pub metallic_roughness_texture: Option<TextureAssetId>,
    pub normal_texture: Option<TextureAssetId>,
    pub normal_scale: f32,
    pub emissive_color: Vector3<f32>,
    pub emissive_strength: f32,
    pub emissive_texture: Option<TextureAssetId>,
    pub occlusion_strength: f32,
    pub occlusion_texture: Option<TextureAssetId>,
    pub alpha_mode: AlphaMode,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub pipeline_key: PipelineKey,
}

pub enum AlphaMode{
    Opaque,
    Mask,
    Blend,
}
```

```rust
context.set_material(entity, Material{
    base_color,
    base_color_texture,
    metallic,
    roughness,
    ..Material::default()
})?;
```

![](../../../assets/material.png)




## MeshAssetIdを指定して描画
`spawn_primitive_from_mesh()`は`MeshAssetId`を指定し、すでに生成されたMeshを使って基本図形を複製することができます。
```rust
if self.cube_mesh_ready && !self.double_created {
    if let Some(mesh) = context.primitive_asset_id(
        PrimitiveType::Cube,
        PipelineKey::Lit3D.required_vertex_layout(),
    ) {
        let texture=context.texture_asset_id("viking_room").ok();
        context.spawn_primitive_from_mesh(
            mesh,
            Material {
                base_color: vec3(1.0, 1.0, 1.0).extend(1.0),
                base_color_texture: texture,
                pipeline_key: PipelineKey::Lit3D,
                ..Material::default()
            },
            Transform {
                position: vec3(-3.0, 0.5, 0.5),
                scale: vec3(0.5, 0.5, 0.5),
                ..Default::default()
            },
        )?;

        self.double_created = true;
    }
}
```

引数には、`MeshAssetId`、`Material`、`Transform`を取り、描画方法と座標情報を設定します。

```rust
fn create_doubles(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
    let cube=context.spawn_cube_3d(
        vec3(-3.0,0.0,0.0),
        0.3,
        vec3(0.0,0.0,0.0),
        vec3(1.0,1.0,1.0),
        1.0,
        None,
        PipelineKey::Lit3D,
    );
    let mesh = context
        .primitive_asset_id(
            PrimitiveType::Cube,
            PipelineKey::Lit3D.required_vertex_layout(),
        )
        .ok_or_else(|| anyhow!("cube lit3d mesh not found"))?;

    let cube = context.spawn_primitive_from_mesh(
        mesh,
        Material {
            base_color: vec3(1.0, 1.0, 1.0).extend(1.0),
            base_color_texture: None,
            pipeline_key: PipelineKey::Lit3D,
            ..Material::default()
        },
        Transform {
            position: vec3(-3.0, 0.5, 0.5),
            scale: vec3(0.3, 0.3, 0.3),
            ..Default::default()
        },
    )?;
    Ok(())
}
```

`Scene::on_enter()`内で、これを呼ぶとコンパイルエラーになります。
```
Error: cube lit3d mesh not found
error: process didn't exit successfully: `target\debug\kani_volcano_tutorial.exe` (exit code: 1)
```
なぜでしょう。一見すると、`spawn_cube3d()`でEntityとメッシュを作成しているから、そこで使用した`MeshAssetId`も使用可能になりそうですが、実は、`context.spawn_primitive_from_mesh()`を呼んだ時点では、メッシュは作られていません。KaniVolcanoでは、Vulkan側にデータを送信する命令は、RenderCommandQueueに入れられ、フレームの終わりにまとめて送信されます。なので、1フレーム以上待ってから、`spawn_primitive_from_mesh()`を呼ぶ必要があります。
```rust
pub struct TutorialScene{
    pub cube_mesh_ready: bool,
    pub double_created: bool,
}

impl Scene for TutorialScene{
    fn name(&self) -> String {
        "TutorialScene".to_string()
    }

    fn on_enter(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        context.set_skybox("ghost_skybox")?;
        self.create_camera(context)?;
        self.create_cube()?;

        Ok(())
    }
    fn update(&mut self, context: &mut UpdateContext<'_>) -> Result<()> {
        if self.cube_mesh_ready && !self.double_created {
            if let Some(mesh) = context.primitive_asset_id(
                PrimitiveType::Cube,
                PipelineKey::Lit3D.required_vertex_layout(),
            ) {
                let texture=context.texture_asset_id("viking_room").ok();
                context.spawn_primitive_from_mesh(
                    mesh,
                    Material {
                        base_color: vec3(1.0, 1.0, 1.0).extend(1.0),
                        base_color_texture: texture,
                        pipeline_key: PipelineKey::Lit3D,
                        ..Material::default()
                    },
                    Transform {
                        position: vec3(-3.0, 0.5, 0.5),
                        scale: vec3(0.5, 0.5, 0.5),
                        ..Default::default()
                    },
                )?;

                self.double_created = true;
            }
        }else{
            self.cube_mesh_ready=true;
        }

        Ok(())
    }

    fn on_exit(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        context.despawn_scene_owned_entities();
        Ok(())
    }

}

impl TutorialScene{
    fn create_camera(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        let camera=context.spawn();
        context.add_component(
            camera,
            TransformComponent {
                transform: Transform{
                    position: vec3(5.0,0.0,0.0),
                    ..Default::default()
                },
            }
        )?;
        context.add_component(
            camera,
            CameraComponent{
                target: vec3(0.0,0.0,0.0),
                fov_y: 45.0,
                near: 0.1, // if objects are within `near`, they are not rendered.
                far: 100.0, // if objects are far than `far`, they are not rendered.
                yaw: std::f32::consts::PI, // horizontal way to move
                pitch: 0.0, // vertical way to move
            },
        )?;
        Ok(())
    }

    fn create_cube(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        let cube=context.spawn_cube_3d(
            vec3(-3.0,0.0,0.0),
            0.3,
            vec3(0.0,0.0,0.0),
            vec3(1.0,1.0,1.0),
            1.0,
            None,
            PipelineKey::Lit3D,
        );
        Ok(())
    }
}
```

![](../../../assets/tutorial_create_double_cubes.png)
