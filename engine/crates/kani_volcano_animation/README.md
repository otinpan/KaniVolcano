# やりたいこと
* glTF、glbのロード。頂点・インデックス・ノード・スキン・アニメーションの保持
* 描画用の`MeshData<V>`への変換はengineで行う
* renderer_vulkanで`load_mesh_from_data`でGPUに転送、MeshHandleの取得
* 現在の`SourceMesh`は静的メッシュ向けで、関節番号やウェイトなどを保持できないため、これらのデータはkani_volcano_animationで必要なものを作る

* Scene
    - ModelInstanceComponent
    -  TransformComponent
* Nodes
    - ParentComponent
    - TransformComponent
    - MeshRendererComponent

* engine: AnimationSystem
    - 再生時刻
    - kani_volcano_animationにポーズ計算の依頼
    - ノード番号 -> EntityIdの対応表
    - 計算結果の反映
* engine: system
    - ワールド変換の計算
* engine: RenderSystem
    - RenderItemで送信


* `laod_gltf_model(path) -> GltfModel` でモデルのロード
    - ModelImageから画像のロード
        gltf::import
        → ModelImage（画素形式を保持）
        → engineでRGBA8へ変換
        → DecodedTexture
        → renderer.upload_decoded_texture(&decoded)
    - 画像登録
    - モデルのロード
    - モデル登録

* 参照カウンタの対応
    - `object_api`でspawnしたらgltf_modelの参照カウンタをインクリメントする
    - `entity_api`でdespawnしたらgltf_modelの参照カウンタをデクリメントする

* `despawn()`ではモデル資産の参照数を1減らして、0になったかを確認する
    - 子entityの削除し、各entityのメッシュ参照を`release_mesh`でリリース
    - ルートのcomponentから`GltrModelAssetId`を取得する
    - そのモデル資産の参照数を1減らす
    - 参照数が0かつ、モデルのauto_release==trueなら、`resources.remove_gltf_model_asset()`を呼ぶ
    - 戻り値のMeshHanleを描画コマンドに渡して、GPUメッシュを破棄する

* ロード途中の失敗時にGPU資産の回収
* テクスチャの個別解放



| 優先 | 機能 | 現在からの進め方 | 残りの重さ |
|---|---|---|---|
| 1 | PBRテクスチャの描画反映 | 専用descriptorを整備し、metallic-roughness → emissive・occlusion → normalの順に接続 | 中〜大 |
| 2 | ロード失敗時のGPU資産回収 | 工程をまたぐ失敗と、GPU作成途中の失敗を回収 | 中 |
| 2 | renderer.refresh_texture_descriptionsのチューニング | 現状リリースと再確保を1度で行っている | 小 |
| 3 | テクスチャ自動解放 | 資産の所有・共有、Material変更、descriptorの寿命を管理 | 大 |
| 4 | glTF, texture (color_space) 非同期ロード | CPU準備をバックグラウンド化し、既存の登録段階へ接続 | 中〜大 |
| 5 | ノードアニメーション→スキニング | まず再生・補間、その後GPUでの頂点変形 | 大 |

```
// PBR material descriptors. Base-color RGB is decoded by the sRGB image format.
// Metallic-roughness uses a linear image, with white as the absent-map fallback.
layout(set = 1, binding = 0) uniform sampler2D baseColorSampler;
layout(set = 1, binding = 1) uniform sampler2D metallicRoughnessSampler;
layout(set = 1, binding = 2) uniform sampler2D emissiveSampler;
layout(set = 1, binding = 3) uniform sampler2D occlusionSampler;
```

* `load_gltf_model`でgltfをロードし、その中にアニメーション用の頂点データが入っているならSkinnedVertexを採用、そうでないならLit3DVertexを採用
* PipelineKey::SkinnedPbr3D => VertexLayout::SkinnedVertexとし、専用のpipelineを作る

## Skeletal Animation
```json
 "nodes" : [ 
    {
      "name": "ArmModel",
      "skin" : 0,
      "mesh" : 0
    }, 
    {
      "name": "RootBone",
      "children" : [ 2 ]
    },
    {
      "name": "ElbowBone",
      "translation" : [ 0.0, 1.0, 0.0 ],
      "rotation" : [ 0.0, 0.0, 0.0, 1.0 ]
    } 
  ],

  "skins" : [ {
    "inverseBindMatrices" : 4, // accessors[4]
    "joints" : [ 1, 2 ], // nodes[1,2] (RootBone, ElbowBone)
    "weights" : [0.25, 0.75] // joints[0, 1]
  } ],
  
  "animations" : [ 
    {
      "channels" : [ {
        "sampler" : 0, // samplers[0]
        "target" : {
          "node" : 2, // nodes[2]
          "path" : "rotation"
        }
      } ],
      "samplers" : [ {
        "input" : 5, // keyframe, accessors[5]
        "interpolation" : "LINEAR",
        "output" : 6 // quaternion, accessors[6]
      } ]
    }],
...
```

`ArmModel`はnodeであり、`skin`と`mesh`のフィールドをもつ。`skin`では`joints`と`weights`が指定されることがある。この場合、`ArmModel`で指定したmeshの各頂点が、どのnodeからどの程度影響を受けるかということが`joints`と`weights`に記されることになる。

具体的な計算は
1. `skins`を持つnodeに関して、ローカル変換行列を作る。Ml=TRS(Translation, Rotation, Scale)
2. `skins`を持つnodeに関して、親のnodeとローカル変換行列からグローバル変換行列を作る。Mg=MpMl (Mp: 親をたどった変換行列)
3. MgにInverse Bind Matrixを適用
4. `skins`で指定した各`joints`に対して、Skinning行列を計算する。S[i]=inverse(Mg) x G_joints[i] x IBM[j] (S: Skinning行列、G_joints: `joints[i]`のグローバル変換行列)
4. `skins`を持つnodeは`meshes`を持つ。`mesh`を参照すると頂点情報を得ることが出来る。この頂点情報`position`、`color`、`tex_coord`、`normal`、`tangent`と`skins`で指定した、`joints`と`weights`から、頂点を計算する。p=sum(joints[i] * weights[i] * S[i])

KaniVolcanoEngineでは
```
モデルのroot Entity
├─ GltfModelRootComponent
├─ TransformComponent
├─ AnimationPlayerComponent
│
└─ node Entity
   ├─ ParentComponent → 親Entity
   ├─ NodeTransformComponent
   ├─ GlobalTransformComponent
   ├─ SkinningComponent (Nodeにskinがある場合)
   │  ├─ model_id / skin_index
   │  ├─ joints: [jointのEntityId, ...]
   │  └─ matrices: [jointごとのスキニング行列, ...]
   │
   ├─ primitive Entity 
   │  ├─ ParentComponent
   │  ├─ TransformComponent
   │  ├─ GlobalTransformComponent
   │  ├─ MeshRendererComponent
   │  └─ VisibilityComponent
   │
   └─ child node Entity 
      ├─ ParentComponent
      ├─ NodeTransformComponent
      ├─ GlobalTransformComponent
      └─ …
```

| Component | 役割 |
|---|---|
| GltfModelRootComponent | モデル資産のIDと、glTFのnode番号からEntityへの対応表を保持 |
| TransformComponent | モデル全体やprimitiveのローカル変換を保持 |
| AnimationPlayerComponent | 再生対象・時刻・速度・ループ状態を保持します。 |
| ParentComponent | 親Entityを指定し、階層を表現します。 |
| NodeTransformComponent | glTF nodeのtranslation・quaternion rotation・scaleを保持 |
| GlobalTransformComponent | 親子変換を合成したワールド行列を保持 |
| SkinningComponent | 使用するskin、jointのEntity一覧、計算結果の行列配列を保持保持 |
| MeshRendererComponent | GPUメッシュとMaterialを保持し、描画対象を指定 |
| VisibilityComponent | 表示・非表示を指定 |

1. AnimationSystemでNodeTransformの更新 (各nodeのローカル変換行列)
2. TransformSystemでGlobalTransformComponentの更新 (グローバル変換行列の更新)
3. SkinnginSystemでSkinningComponentを更新 (Skinning行列の更新)
4. Shaderで各頂点の座標を計算。GPUに`joints`, `weights`などの頂点データを渡して、Shaderで各頂点について計算する。また、Skinning行列もGPUにSSBOなどで渡す必要がある。
