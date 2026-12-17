# App API
Appから呼び出せるAPIの一覧です。
```rust
fn main()  -> Result<()>{
    pretty_env_logger::init();
    run(
        EngineConfig {
            title: "Vulkan Tutorial".to_string(), 
            width: 1024, 
            height: 768,
        },
        |app|{
            app.create_skybox(20.0)?;
            load_assets(app)?;
            app.add_scene(TutorialScene{})?;
            app.set_current_scene("TutorialScene")?;
            Ok(())
        }
    )
}
```

## Assets
モデルやテクスチャをAppからロードすることができます。  
モデルやテクスチャはロード時にGPUへ転送されます。EntityやglTFモデル資産が保持する参照をカウントし、最後の参照が外れたとき、`auto_release=true`の資産を自動解放します。単にロードしてIDを取得しただけではEntityからの参照は増えません。

`auto_release=false`なら未使用になっても保持します。参照数が0なら、[Asset API](Asset.md)の`unload_mesh()`・`unload_texture()`・`unload_gltf_model()`で明示解放できます。解放後の再使用には再ロードが必要です。glTFモデル解放時の依存資産も、それぞれの参照数と`auto_release`に従います。

### `obj`ファイルのロード
```rust
unsafe{
    // load model from assets/models
    app.load_model(
        "viking_room_lit3d",
        "assets/models/viking_room.obj",
        PipelineKey::Lit3D,
        false,
    )?;
}
```
1. モデルに付ける名前
2. ファイルのパス
3. パイプラインの種類
4. モデルを自動的に解放するか

を指定します  

### `glTF`、`glb`ファイルのロード
```rust
app.load_gltf_model(
    "teacup",
    "assets/models/teacup.glb",
    true,
)?;
```
1. モデルに付ける名前
2. ファイルのパス
3. モデルを自動的に解放するか

を指定します。Pipelineは自動的に決定されます。

skin・morph target付きモデルも同じAPIでロードできます。基本メッシュの法線がない場合は三角形ごとの法線を自動生成します（頂点数が増える場合があります）。再生方法は[Animation API](Animation.md)を参照してください。

### `png`ファイルのロード
```rust
unsafe{
    // load textures from assets/textures/
    app.load_texture(
        "ghost",
        "assets/textures/ghost.png",
        true,
    )?;

    app.load_texture_with_color_space(
        "face", 
        "assets/textures/texture.png", 
        TextureColorSpace::Linear,
        true,
    )?;
}
```
1. テクスチャに付ける名前
2. テクスチャのパス
3. 画像を自動的に解放するか

`load_texture_with_color_space()`は第3引数に色空間、第4引数に`auto_release`を指定します。`load_texture()`では`TextureColorSpace::Srgb`で、サンプリング時に自動的にLinearに変換します。

### Skybox
Skyboxとは背景に表示される立方体のことです。ワールドに立方体を置き、その内側に指定したテクスチャを張ることが出来ます。  
まず、テクスチャを張るための立方体を作成します。
```rust
app.create_skybox(20.0)?;
```
立方体の1辺の長さの半分の長さを指定します。この場合、1辺の長さは40.0になります。  
次に、Skyboxに張るテクスチャをロードします。この時点では、ただテクスチャをロードするだけで、Skyboxに張ることはできません。
```rust
unsafe{
    // load skybox texture.
    // need to select 6 textures
    app.load_skybox_texture(
        "ghost_skybox",
        [
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
            "assets/textures/ghost.png",
        ],
    )?;
}
```

1. Skyboxに付ける名前
2. 各面にはる画像

### Font
フォントをロードすることが出来ます。テキストを描画するときは、事前にロードしたフォントを指定する必要があります。
```rust
unsafe fn load_fonts(app: &mut App) -> Result<()>{
    app.load_font("eng_font", r"C:\Windows\Fonts\arial.ttf")?;
    app.load_font("jpn_font", r"C:\Windows\Fonts\NotoSansJP-VF.ttf")?;
    Ok(())
}
```

## Scene
現段階ではSceneの管理はAppで行います。
### Sceneの作成
まずはSceneを作成する必要があります。Sceneは`Scene`トレイトを実装することで作成できます。
```rust
pub struct TutorialScene{}

impl Scene for TutorialScene{
    fn name(&self) -> String{
        "TutorialScene".to_string()
    }

    fn on_enter(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        Ok(())
    }

    fn on_update(&mut self, context: &mut  UpdateContext<'_>) -> Result<()>{
        Ok(())
    }

    fn on_exit(&mut self, context: &mut SceneContext<'_>) -> Result<()>{
        Ok(())
    }
}
```

* `name()`: Sceneの名前を登録
* `on_enter()`: Sceneに入ったときに呼ばれる関数
* `on_update()`: 毎フレーム呼ばれる関数
* `on_exit()`: Sceneから出るときに呼ばれる関数 

### Scene登録
作成したSceneはAppに登録する必要があります。
```rust
app.add_scene(TutorialScene{})?;
```
引数にはSceneのインスタンスを渡します。

### Scene切り替え
作成したSceneに切り替えるには、`set_current_scene()`を呼び出します。
```rust
app.set_current_scene("TutorialScene")?;
```

ここでは、Sceneで実装した`name()`で登録した名前を指定します。  

現段階では、SceneはAppからしか切り替えることが出来ません。今後は、`CommandContext`や`UpdateContext`からも切り替えられるように更新する予定です。

## 固定更新間隔の設定

固定更新の間隔を秒単位で指定します。デフォルトは1/60秒です。

```rust
app.set_fixed_delta_time(1.0 / 60.0)?;
```

ゼロ・負数・非有限値を指定するとエラーになります。

