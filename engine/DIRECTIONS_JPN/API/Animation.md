# Animation API

glTF / GLBのnode animation（移動・回転・拡大縮小）とskeletal animation（スキニング）を共通のAPIで再生します。`SceneContext`・`UpdateContext`・`CommandContext`から使用できます。

## 前提

- モデルを先にロードしてください。非同期ロードの場合は完了を待ちます。
- 対象は`spawn_gltf_model()`が返すroot Entityです。`GltfModelRootComponent`と、有効なモデル資産が必要です。
- `AnimationSystem`をSceneに登録してください。APIだけでは再生時刻や姿勢は更新されません。
- node animationとskeletal animationに対応しています。morph targets・morph animationは未対応で、ロード時にエラーになります。
- 1インスタンスで同時に再生できるアニメーションは1つです。ブレンド・レイヤーには未対応です。

## ロードと再生

```rust
// Appの初期化時
unsafe {
    app.load_gltf_model("animated_box", "assets/models/box_animated.glb", false)?;
}
```

```rust
use kani_volcano_engine::prelude::*;

// Sceneのon_enter内
context.add_fixed_update_system("animation", AnimationSystem::default());
let entity = context.spawn_gltf_model("animated_box", Transform::default(), None)?;

if context.animation_count(entity)? > 0 {
    context.play_animation(entity, 0)?;
}
```

`play_animation()`は必要に応じて`AnimationPlayerComponent`を追加し、指定したアニメーションを時刻0から再生します。既存Playerの速度・ループ設定は維持します。初期値は速度`1.0`、ループ有効です。

`AnimationSystem`がnodeの姿勢を更新し、描画前の`TransformSystem`が親子関係を反映します。同じSystemを通常更新と固定更新の両方に登録しないでください。

skin付きモデルでは、エンジンが`SkinningSystem`を実行して頂点変形用の行列を更新します。ユーザによる登録は不要です。同じモデルを複数spawnした場合も、各root Entityで再生状態を独立して操作できます。

## 再生操作

| API | 動作 |
|---|---|
| `play_animation(entity, index)` | インデックスで選択し、先頭から再生 |
| `play_animation_by_name(entity, name)` | glTF内で最初に名前が一致したアニメーションを先頭から再生 |
| `pause_animation(entity)` | 現在時刻で一時停止 |
| `resume_animation(entity)` | 現在時刻から再開 |
| `set_animation_time(entity, time)` | 秒単位で再生位置を指定。再生・停止状態は維持 |
| `set_animation_speed(entity, speed)` | `1.0`で通常速度、`0.0`で時間固定、負数で逆再生 |
| `set_animation_looping(entity, looping)` | ループの有効・無効を設定 |

すべて`Result<()>`を返します。再生以外の操作にはPlayerが必要です。存在しないモデル・アニメーションや不正な値はエラーになります。時刻は`0..=duration`の有限値、速度は有限値を指定してください。

ループ無効時は終端で停止します。一時停止中も指定時刻の姿勢を反映するため、`set_animation_time()`で姿勢を確認できます。

## 一覧と状態の取得

```rust
for index in 0..context.animation_count(entity)? {
    let name = context.animation_name(entity, index)?;
    println!("{index}: {}", name.unwrap_or("(unnamed)"));
}

if let Some(player) = context.get_component::<AnimationPlayerComponent>(entity) {
    println!("index={}, time={}", player.animation_index(), player.time());
}
```

`animation_name()`は`Result<Option<&str>>`を返します。名前未設定なら`None`、範囲外ならエラーです。文字列のコピーは行いません。

Playerには`animation_index()`・`time()`・`speed()`・`is_looping()`・`is_playing()`があります。内部状態は非公開なので、変更にはAnimation APIを使用してください。
