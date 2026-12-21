# Light API

`LightApi`は`SceneContext`・`UpdateContext`・`CommandContext`で使用できます。各関数はライトをEntityとして作成し、`Result<EntityId>`を返します。照明用のSystemを追加する必要はありません。

ライトが反映されるのは`Lit3D`・`Pbr3D`・`SkinnedPbr3D`です。`Mesh3D`はライトの影響を受けません。

| 関数 | 用途 | 同時描画の上限 |
|---|---|---|
| `spawn_point_light(position, light)` | 指定位置から全方向を照らす | 8灯 |
| `spawn_spot_light(transform, light)` | 指定位置から円錐状に照らす | 8灯 |
| `spawn_directional_light(rotation, light)` | シーン全体を一定方向から照らす | 1灯 |
| `spawn_ambient_light(light)` | シーン全体の環境光を設定する | 1灯 |

上限を超えると、種類ごとに描画可能なライトを収集順に上限まで使用します。

## ライトの配置

`Scene::on_enter()`で、暖色のポイントライトと原点を真上から照らす青いスポットライトを配置する例です。

```rust
use cgmath::vec3;
use kani_volcano_engine::prelude::*;

context.spawn_ambient_light(AmbientLightComponent::default())?;
context.spawn_directional_light(vec3(0.0, 45.0, 0.0), DirectionalLightComponent::default())?;

context.spawn_point_light(
    vec3(0.0, 2.0, 1.0),
    PointLightComponent {
        color: vec3(1.0, 0.6, 0.3),
        intensity: 2.0,
        range: 6.0,
    },
)?;

let spot = context.spawn_spot_light(
    Transform {
        position: vec3(0.0, 0.0, 4.0),
        rotation: vec3(0.0, 90.0, 0.0),
        ..Default::default()
    },
    SpotLightComponent {
        color: vec3(0.3, 0.6, 1.0),
        intensity: 3.0,
        range: 10.0,
        inner_angle: 15.0,
        outer_angle: 25.0,
    },
)?;
```

- `color`はRGB、`intensity`は色に掛ける強度です。
- `range`は光が届く距離です。有限の正の値を指定します。
- スポットライトと平行光源はローカルの+X方向を照らします。`rotation`は度数法で、Y軸に90度回転すると−Z方向を向きます。親がある場合は親の変換も反映されます。
- `inner_angle`と`outer_angle`は中心軸からの半角（度）です。内側から外側にかけて光が弱まります。`0 <= inner_angle < outer_angle <= 180`を満たしてください。

## 変更と削除

作成時の`EntityId`をSceneやSystemに保存し、`update()`で使用します。以下の`spot`は保存したIDです。

```rust
if let Some(light) = context.get_component_mut::<SpotLightComponent>(spot) {
    light.intensity = 5.0;
}
if let Some(t) = context.get_component_mut::<TransformComponent>(spot) {
    t.transform.position.x = 2.0;
}
```

- 設定は`context.get_component::<SpotLightComponent>(spot)`で取得できます。環境光には`TransformComponent`がありません。
- 一時的に消すには`VisibilityComponent.is_visible`を`false`にし、再表示するときは`true`に戻します。削除する場合は`context.despawn(spot)`を呼びます。
- 有効な環境光がない場合は既定の環境光（RGB各`0.1`、強度`1.0`）が使われます。環境光を完全に消すには、表示したまま強度を`0.0`にします。

カメラ追従ライトは自動では追加されません。[カメラに追従する例](../../examples/basic_3d/src/lighting.rs)と[複数のスポットライトを動かす例](../../examples/basic_3d/src/basic_field_scene.rs)も参照してください。
