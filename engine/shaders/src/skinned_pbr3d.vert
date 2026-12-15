#version 450

layout(set = 0, binding = 0) uniform GlobalUniform {
  mat4 view;
  mat4 proj;
} ubo;

layout(std430, set = 3, binding = 0) readonly buffer SkinningBuffer {
  mat4 jointMatrices[];
} skinning;

struct MorphDelta {
  vec4 position;
  vec4 normal;
  vec4 tangent;
};

layout(std430, set = 4, binding = 0) readonly buffer MorphTargets {
  MorphDelta deltas[];
} morph;

layout(std430, set = 4, binding = 1) readonly buffer MorphState {
  uvec4 counts; // vertex count, target count, padding, padding
  float weights[];
} morphState;

// Bytes 64..119 hold PBR material data.
// command must supply these uints at offsets 120 and 124.
layout(push_constant) uniform PushConstants {
  mat4 model;
  layout(offset = 120) uint skinOffset; // mat4 index, not a byte offset
  layout(offset = 124) uint jointCount;
} pcs;

layout(location = 0) in vec3 inPosition;
layout(location = 1) in vec3 inColor;
layout(location = 2) in vec2 inTexCoord;
layout(location = 3) in vec3 inNormal;
layout(location = 4) in vec4 inTangent;
layout(location = 5) in uvec4 inJoints;
layout(location = 6) in vec4 inWeights;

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
  mat4 skinMatrix = mat4(0.0);
  float totalWeight = 0.0;
  for (int i = 0; i < 4; ++i) {
    // Zero-weight slots need not reference a valid joint.
    if (inWeights[i] > 0.0 && inJoints[i] < pcs.jointCount) {
      skinMatrix += inWeights[i] * skinning.jointMatrices[pcs.skinOffset + inJoints[i]];
      totalWeight += inWeights[i];
    }
  }
  skinMatrix = totalWeight > 0.0 ? skinMatrix / totalWeight : mat4(1.0);
  mat4 worldMatrix = pcs.model * skinMatrix;
  vec4 worldPos = worldMatrix * vec4(position, 1.0);
  mat3 linearMatrix = mat3(worldMatrix);
  float det = determinant(linearMatrix);
  // Blended bone transforms can become singular. Avoid inverse() in that case.
  vec3 normal = abs(det) > 1e-8
      ? transpose(inverse(linearMatrix)) * baseNormal
      : linearMatrix * baseNormal;
  normal *= inversesqrt(max(dot(normal, normal), 1e-12));

  gl_Position = ubo.proj * ubo.view * worldPos;
  fragColor = inColor;
  fragTexCoord = inTexCoord;
  fragNormal = normal;
  fragWorldPos = worldPos.xyz;
  fragTangent = vec4(linearMatrix * tangent,
      inTangent.w * (det < 0.0 ? -1.0 : 1.0));
}
