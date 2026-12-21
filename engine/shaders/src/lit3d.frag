#version 450

const int MAX_POINT_LIGHTS = 8;
const int MAX_SPOT_LIGHTS = 8;

layout(set = 1, binding = 0) uniform sampler2D texSampler;

layout(set = 2, binding = 0) uniform LightUniform {
  vec4 directionalDirection;
  vec4 directionalColor;
  vec4 ambientColor;

  // x = spot light count, y = point light count
  vec4 lightParams;

  vec4 pointLightPositions[MAX_POINT_LIGHTS];
  vec4 pointLightColors[MAX_POINT_LIGHTS];

  vec4 spotLightPositions[MAX_SPOT_LIGHTS];
  vec4 spotLightDirections[MAX_SPOT_LIGHTS];
  vec4 spotLightColors[MAX_SPOT_LIGHTS];
  vec4 spotLightConeParams[MAX_SPOT_LIGHTS];
} light;

layout(push_constant) uniform PushConstants {
  layout(offset = 64) vec4 materialColor;
  vec4 materialFlags;
} pcs;

layout(location = 0) in vec3 fragColor;
layout(location = 1) in vec2 fragTexCoord;
layout(location = 2) in vec3 fragNormal;
layout(location = 3) in vec3 fragWorldPos;

layout(location = 0) out vec4 outColor;

void main() {
  vec4 base = pcs.materialColor;

  if (pcs.materialFlags.x > 0.5) {
    base *= texture(texSampler, fragTexCoord);
  }

  vec3 normal = normalize(fragNormal);
  vec3 lighting = light.ambientColor.rgb * light.ambientColor.a;

  // RenderSystem supplies unit directional and spot light vectors.
  vec3 dirLightDir = -light.directionalDirection.xyz;
  float dirDiffuse = max(dot(normal, dirLightDir), 0.0);
  lighting += light.directionalColor.rgb * light.directionalColor.a * dirDiffuse;

  int pointLightCount = int(light.lightParams.y);

  for (int i = 0; i < pointLightCount; i++) {
    vec3 toLight = light.pointLightPositions[i].xyz - fragWorldPos;
    float radius = light.pointLightPositions[i].w;
    float distanceSq = dot(toLight, toLight);
    if (radius <= 0.0 || distanceSq >= radius * radius) {
      continue;
    }
    float invDistance = inversesqrt(max(distanceSq, 1e-12));
    vec3 L = toLight * invDistance;
    float falloff = 1.0 - (distanceSq * invDistance) / radius;
    float attenuation = falloff * falloff;
    vec3 radiance = light.pointLightColors[i].rgb * light.pointLightColors[i].a * attenuation;
    lighting += radiance * max(dot(normal, L), 0.0);
  }

  int spotLightCount = int(light.lightParams.x);

  for (int i = 0; i < spotLightCount; i++) {
    vec3 toLight = light.spotLightPositions[i].xyz - fragWorldPos;
    float radius = light.spotLightPositions[i].w;
    float distanceSq = dot(toLight, toLight);
    if (radius <= 0.0 || distanceSq >= radius * radius) {
      continue;
    }
    float invDistance = inversesqrt(max(distanceSq, 1e-12));
    vec3 L = toLight * invDistance;
    float theta = dot(-L, light.spotLightDirections[i].xyz);
    float inner = light.spotLightConeParams[i].x;
    float outer = light.spotLightConeParams[i].y;
    float cone = inner > outer ? smoothstep(outer, inner, theta) : step(outer, theta);
    if (cone <= 0.0) {
      continue;
    }
    float falloff = 1.0 - (distanceSq * invDistance) / radius;
    float attenuation = falloff * falloff * cone;
    vec3 radiance = light.spotLightColors[i].rgb * light.spotLightColors[i].a * attenuation;
    lighting += radiance * max(dot(normal, L), 0.0);
  }

  vec3 rgb = base.rgb * fragColor * lighting;

  outColor = vec4(rgb, base.a);
}
