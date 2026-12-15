#version 450

layout(set = 0, binding = 0) uniform GlobalUniform {
  mat4 view;
  mat4 proj;
} ubo;

struct MorphDelta {
  vec4 position;
  vec4 normal;
  vec4 tangent;
};

layout(std430, set = 3, binding = 0) readonly buffer MorphTargets {
  MorphDelta deltas[];
} morph;

layout(std430, set = 3, binding = 1) readonly buffer MorphState {
  uvec4 counts; // vertex count, target count, padding, padding
  float weights[];
} morphState;

layout(push_constant) uniform PushConstants {
  mat4 model;
} pcs;

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inColor;
layout(location = 2) in vec2 inTexCoord;
layout(location = 3) in vec3 inNormal;
layout(location = 4) in vec4 inTangent;

layout(location = 0) out vec3 fragColor;
layout(location = 1) out vec2 fragTexCoord;
layout(location = 2) out vec3 fragNormal;
layout(location = 3) out vec3 fragWorldPos;
layout(location = 4) out vec4 fragTangent;

void main() {
  vec3 position = inPosition;
  vec3 baseNormal = inNormal;
  vec3 tangent = inTangent.xyz;
  // Indexed draws use vertexOffset = 0; target data follows the vertex buffer order.
  uint vertexIndex = uint(gl_VertexIndex);
  if (vertexIndex < morphState.counts.x) {
    for (uint target = 0; target < morphState.counts.y; ++target) {
      float weight = morphState.weights[target];
      if (weight == 0.0) { continue; }
      MorphDelta delta = morph.deltas[target * morphState.counts.x + vertexIndex];
      position += delta.position.xyz * weight;
      baseNormal += delta.normal.xyz * weight;
      tangent += delta.tangent.xyz * weight;
    }
  }
  vec4 worldPos = pcs.model * vec4(position, 1.0);
  mat3 normalMatrix = transpose(inverse(mat3(pcs.model)));

  gl_Position = ubo.proj * ubo.view * worldPos;
  fragColor = inColor;
  fragTexCoord = inTexCoord;
  vec3 normal = normalMatrix * baseNormal;
  fragNormal = normal * inversesqrt(max(dot(normal, normal), 1e-12));
  fragWorldPos = worldPos.xyz;
  // Tangents follow the surface direction; normals use the inverse transpose.
  // Preserve handedness when the model transform mirrors the surface.
  fragTangent = vec4(mat3(pcs.model) * tangent,
      inTangent.w * sign(determinant(mat3(pcs.model))));
}
