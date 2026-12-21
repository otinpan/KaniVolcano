# Animation API

glTF / GLBのnode animation（移動・回転・拡大縮小）、skeletal animation（スキニング）、morph animationを共通のAPIで再生します。`SceneContext`・`UpdateContext`・`CommandContext`から使用できます。

## 前提

- モデルを先にロードしてください。非同期ロードの場合は完了を待ちます。
- 対象は`spawn_gltf_model()`が返すroot Entityです。`GltfModelRootComponent`と、有効なモデル資産が必要です。
- `AnimationSystem`をSceneに登録してください。APIだけでは再生時刻や姿勢は更新されません。
- STEP・LINEAR・CUBICSPLINE補間に対応しています。
- 1インスタンスにつき通常は1クリップ、クロスフェード中は最大2クリップを評価します。アニメーションレイヤーには未対応です。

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

## Morph animation

Morph Targetの位置・法線・接線の差分を、weightsに応じて頂点へ適用します。skeletal animationとの併用も可能です。

モデルのロードと`AnimationSystem`の登録後、通常と同じAPIで再生します。選択するアニメーションには、対象nodeのweightsを更新するtrackが必要です。

```rust
let entity = context.spawn_gltf_model("morph_model", Transform::default(), None)?;
context.play_animation(entity, 0)?;
```

- 初期weightsはnode指定、mesh指定の順に使用し、未指定なら0になります。アニメーションがなくても初期weightsは描画に反映されます。
- `AnimationSystem`が各インスタンスのweightsを更新します。Morph専用Systemの登録は不要です。
- 法線・接線のtarget差分がない場合、その差分は0として扱います。変形に合わせた差分の自動生成は行いません。

## モデル情報の取得

`model`は`gltf_model_asset_id()`で取得したモデル資産のID、`entity`は生成したインスタンスのroot Entityです。各APIは`Result`を返します。

| API | 取得内容 |
|---|---|
| `model_node_count(model)` | モデル全体のnode数 |
| `model_node_name(model, index)` | node名。未設定なら`None` |
| `model_node_index(model, name)` | 名前が完全一致する最初のnodeのindex。該当なしはエラー |
| `model_node_transform(model, index)` | 初期ローカル姿勢（`NodeTransformComponent`） |
| `model_node_children(model, index)` | 直接の子nodeのindex一覧（`&[usize]`） |
| `model_skin_joints(model, skin_index)` | skinのjoint順に並んだnodeのindex一覧（`&[usize]`） |
| `model_node_morph_target_count(model, index)` | Morph Target数。対象なしなら0 |
| `model_node_weights(model, index)` | 初期weights（`Option<&[f32]>`）。node・meshともに未指定なら`None` |
| `model_node_entity(entity, index)` | 対応するEntityId。未生成・削除済みなら`None`、範囲外はエラー |

現在の姿勢は`model_node_entity()`で取得したEntityの`NodeTransformComponent`から読み取れます。

## 再生操作

| API | 動作 |
|---|---|
| `play_animation(entity, index)` | glTF内蔵アニメーションをindexで選択し、先頭から再生 |
| `play_animation_by_name(entity, name)` | glTF内で最初に名前が一致したアニメーションを先頭から再生 |
| `play_registered_animation(entity, id)` | 自作アニメーションを`AnimationAssetId`で選択し、先頭から再生 |
| `pause_animation(entity)` | 現在時刻で一時停止 |
| `resume_animation(entity)` | 現在時刻から再開 |
| `set_animation_time(entity, time)` | 秒単位で再生位置を指定。再生・停止状態は維持 |
| `set_animation_speed(entity, speed)` | `1.0`で通常速度、`0.0`で時間固定、負数で逆再生 |
| `set_animation_looping(entity, looping)` | ループの有効・無効を設定 |

すべて`Result<()>`を返します。再生以外の操作にはPlayerが必要です。存在しないモデル・アニメーションや不正な値はエラーになります。時刻は`0..=duration`の有限値、速度は有限値を指定してください。

ループ無効時は終端で停止します。一時停止中も指定時刻の姿勢を反映するため、`set_animation_time()`で姿勢を確認できます。

## クロスフェード

再生中のクリップから別のクリップへ徐々に切り替えます。モデル内蔵と自作のクリップを組み合わせられます。

| API | 遷移先 |
|---|---|
| `crossfade_animation(entity, index, duration)` | glTF内のindex |
| `crossfade_animation_by_name(entity, name, duration)` | glTF内で最初に名前が一致したクリップ |
| `crossfade_registered_animation(entity, id, duration)` | 登録済みの`AnimationAssetId` |

例えば、`robot_expressive.glb`を生成した後に待機を開始し、移動開始時に0.3秒かけて歩行へ切り替えます。

```rust
// on_enter()で再生を開始
context.play_animation_by_name(entity, "Idle")?;
```

```rust
// 移動を開始したときに一度だけ呼ぶ
context.crossfade_animation_by_name(entity, "Walking", 0.3)?;
```

- `duration`は遷移時間（秒）です。有限の非負値を指定します。`0.0`またはPlayerがない場合は即時再生します。毎フレーム呼ぶと遷移が毎回やり直しになります。
- 遷移先は時刻0から始まり、速度とループ設定を引き継ぎます。遷移中の時刻・速度・ループ設定の変更は遷移先に適用されます。`pause_animation()`で両クリップと遷移を一時停止し、`resume_animation()`で再開します。
- 同じnode・属性の値を合成します。移動・拡大縮小・Morph Weightは線形補間、回転は球面線形補間（SLERP）です。片方にしかない属性は、もう片方にモデルの初期値を使います。
- 遷移中に`play_*`で即時再生すると遷移は終了します。別のクロスフェードを始めると直前の遷移先が新しい遷移元になるため、姿勢が急に変わることがあります。

### ロボットの比較デモ

`engine`ディレクトリで`cargo run -p basic_3d --release`を実行すると、[EditAnimationScene](../../examples/basic_3d/src/edit_animation_scene.rs)が開きます。2体のロボットが3秒ごとに自作クリップ`robot_guard`と`robot_cheer`を切り替えます。左は即時、右は1秒かけて腕の動きと表情が変わります。

```rust
// nextは2体で共有するAnimationAssetId
context.play_registered_animation(left, next)?;
context.crossfade_registered_animation(right, next, 1.0)?;
```

`Space`で手動切り替え（再生中かつ遷移中でないとき）、`P`で一時停止・再開、`L`でスポットライトの切り替え、`0`でBasic3dSceneへ移動します。

## 一覧と状態の取得

`animation_count()`と`animation_name()`はglTF内蔵アニメーションが対象です。自作アニメーションは[Asset API](Asset.md)の`animation_assets()`で一覧を取得します。

```rust
for index in 0..context.animation_count(entity)? {
    let name = context.animation_name(entity, index)?;
    println!("{index}: {}", name.unwrap_or("(unnamed)"));
}

if let Some(player) = context.get_component::<AnimationPlayerComponent>(entity) {
    println!("source={:?}, time={}", player.source(), player.time());
}
```

`animation_name()`は`Result<Option<&str>>`を返します。名前未設定なら`None`、範囲外ならエラーです。文字列のコピーは行いません。

`source()`は内蔵なら`AnimationSource::Model(index)`、自作なら`AnimationSource::Registered(id)`を返します。`time()`・`speed()`・`is_looping()`・`is_playing()`で再生状態を確認できます。

遷移中の`source()`と`time()`は遷移先の情報です。`is_transitioning()`で遷移中かを確認できます。`previous_source()`は遷移元、`transition_progress()`は進捗（`0.0`〜`1.0`）を返し、遷移していないときはどちらも`None`です。

## 任意アニメーションの作成

右腕を上げて戻す動きと、球の形を変える動きを作る独立した例です。Appの初期化時に次の名前でモデルをロードします。

```rust
unsafe {
    app.load_gltf_model("skeletal_model", "assets/models/cesium_man.glb", false)?;
    app.load_gltf_model("kick_sphere", "assets/models/morph_sphere.glb", false)?;
}
```

### 1. 対象nodeの確認

手順1〜5はSceneの`on_enter()`内で順に実行します。`AnimationSystem`はSceneに一度だけ登録してください。

```rust
use kani_volcano_engine::prelude::*;
use cgmath::{vec3, Deg, Quaternion, Rotation3};

context.add_fixed_update_system("animation", AnimationSystem::default());
let model = context.gltf_model_asset_id("skeletal_model")?;
for index in 0..context.model_node_count(model)? {
    println!("{index}: {:?}", context.model_node_name(model, index)?);
}
```

### 2. 初期姿勢の取得

`AnimationTrack.node`にはモデル内のnode indexを指定します。同名のnodeが複数ある場合は、一覧で目的のindexを確認してください。

```rust
let arm = context.model_node_index(model, "Skeleton_arm_joint_R")?;
let start = context.model_node_transform(model, arm)?.rotation;
let end = start * Quaternion::from_angle_x(Deg(45.0));
```

### 3. キーフレームの作成

0.5秒で右腕をローカルX軸まわりに45度回転させ、1秒で初期姿勢に戻します。各キーには親nodeから見たローカル姿勢を指定します。回転の格納順は`[x, y, z, w]`です。

```rust
let rotation = |q: Quaternion<f32>| [q.v.x, q.v.y, q.v.z, q.s];
let clip = ModelAnimation {
    tracks: vec![AnimationTrack {
        node: arm,
        time: vec![0.0, 0.5, 1.0],
        interpolation: Interpolation::Linear,
        values: AnimationValues::Rotation(vec![rotation(start), rotation(end), rotation(start)]),
    }],
    ..Default::default()
};
```

### 4. 登録と再生

登録時に全trackの最終時刻から`duration`が決まります。再生には`spawn_gltf_model()`が返したroot Entityを使います。

```rust
let fighter = context.spawn_gltf_model("skeletal_model", Transform {
    rotation: vec3(90.0, 90.0, 0.0),
    ..Default::default()
}, None)?;
let arm_id = context.register_animation("arm_raise", clip)?;
context.play_registered_animation(fighter, arm_id)?;
context.set_animation_looping(fighter, false)?;
```

`play_registered_animation()`で即時に切り替えると、新しいクリップにtrackがない属性は直前の値を維持します。例えば右腕を元に戻すには、次のクリップにも右腕の初期回転を指定します。

### 5. Morph Animationの作成

球の2つのMorph Targetを順番に適用します。`values`には各時刻のweightsをTarget順に並べます。最初と最後はモデルの初期値を使います。

```rust
let sphere_model = context.gltf_model_asset_id("kick_sphere")?;
let node = context.model_node_index(sphere_model, "AnimatedMorphSphere")?;
let target_count = context.model_node_morph_target_count(sphere_model, node)?;
anyhow::ensure!(target_count == 2, "Expected two morph targets");
let rest = context.model_node_weights(sphere_model, node)?.unwrap_or(&[0.0, 0.0]);
let morph = ModelAnimation {
    tracks: vec![AnimationTrack {
        node,
        time: vec![0.0, 0.5, 1.0, 1.5],
        interpolation: Interpolation::Linear,
        values: AnimationValues::Weights {
            target_count,
            values: vec![rest[0], rest[1], 1.0, 0.0, 0.0, 1.0, rest[0], rest[1]],
        },
    }],
    ..Default::default()
};
let sphere = context.spawn_gltf_model("kick_sphere", Transform {
    position: vec3(0.0, 1.2, 0.8),
    scale: vec3(0.2, 0.2, 0.2),
    ..Default::default()
}, None)?;
let morph_id = context.register_animation("sphere_shape", morph)?;
context.play_registered_animation(sphere, morph_id)?;
```

再生時に対象nodeが生成されていない場合や、Morph Target数が一致しない場合はエラーになります。別モデルで再利用する場合は、同じnode indexが同じ部位を指すことも確認してください。

### 6. アニメーションの解放

再生終了後もPlayerは資産を参照します。以下は再生を確認した後、モデルを残して自作アニメーションを解放する例です。後から操作できるよう、EntityIdとAnimationAssetIdはSceneなどに保存してください。

```rust
context.remove_component::<AnimationPlayerComponent>(fighter);
context.remove_component::<AnimationPlayerComponent>(sphere);
context.unload_animation(arm_id)?;
context.unload_animation(morph_id)?;
```

Scene所有のEntityは通常、`on_exit()`の前にdespawnされます。他に参照がなければ、`on_exit()`では資産の解放だけで済みます。
