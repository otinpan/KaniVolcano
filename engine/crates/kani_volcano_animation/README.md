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
5. `skins`を持つnodeは`meshes`を持つ。`mesh`を参照すると頂点情報を得ることが出来る。この頂点情報`position`、`color`、`tex_coord`、`normal`、`tangent`と`skins`で指定した、`joints`と`weights`から、頂点を計算する。p=sum(joints[i] * weights[i] * S[i])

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
4. Shaderで各頂点の座標を計算。GPUに`joints`, `weights`などの頂点データを渡して、Shaderで各頂点について計算する。また、Skinning行列もGPUにSSBOなどで確保する必要がある。

## 実装
`SkinningComponent`からSkinning行列の参照をrendrerに渡す。


```rust
pub unsafe fn render(&mut self, window: &Window) -> Result<()> {
    // send skinning matrixs to renderer
    let skins = self.scheduler.render_system.skinning_entities.iter().map(|&entity| {
        self.world.get_component::<crate::SkinningComponent>(entity)
            .map(|skin| skin.matrices.as_slice())
            .with_context(|| format!("SkinningComponent missing for {entity:?}"))
    }).collect::<Result<Vec<_>>>()?;
    self.renderer.render(window, &skins)
}
```


rendrer側は、毎回すべてのSkinning行列をBuffer (保存領域) の先頭から書き直す。現在のBuffer容量が不足した場合はGPUメモリの再確保を行う。

キャラクターのJoint行列はほぼ毎フレーム変化するはずであるため、全て上書きする。

* `STORAGE_BUFFER`: SSBOの指定。ShaderからSkinning行列を参照でき、大きなサイズの配列やサイズの異なる配列を扱うのに適しているらしい
* `HOST_VISIBLE`: CPUからBufferのメモリにアクセス可能
* `HOST_COHERENT`: CPUによる書き込みをGPUから参照可能にする際、明示的なFlushが不要になる


`upload_skinning_matrices()`では、CPU上で計算したSkinning行列を、Strage Buffer (SSBO) にコピーする。その後、Descriptor Setを更新して、Shaderの参照先を新しいBufferに変更し、古いBufferは解放する。これによりShaderから、CPUからGPUにコピーされたSkinning行列を得ることが出来る。

`buffer::create_buffer()`でメモリ領域を確保し、`map_memory()`でそのポインタを取得する。`copy_nonoverlapping()`では、取得したGPU領域に、参照されたCPUメモリ上のMatrix4配列をコピーする。`update_descriptor_sets()`では、Descriptor Setを更新し、

これにより、毎回Skinning行列自体をGPUに送信する必要がなくなる。
```rust
/// Caller must wait for the current frame's fence before updating its buffer.
unsafe fn upload_skinning_matrices(&mut self, skins: &[&[Matrix4<f32>]]) -> Result<()> {
    let count = skins.iter().try_fold(0usize, |total, skin| {
        total.checked_add(skin.len()).ok_or_else(|| anyhow!("Skinning matrix count overflow"))
    })?;
    let matrix_size = std::mem::size_of::<Matrix4<f32>>();
    let bytes = count.checked_mul(matrix_size)
        .ok_or_else(|| anyhow!("Skinning buffer size overflow"))?;
    if self.skinning_buffers.is_empty() {
        self.skinning_buffers.resize_with(MAX_FRAMES_IN_FLIGHT, || SkinningBuffer {
            buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(),
            capacity: 0, ranges: Vec::new(),
        });
    }
    // get current frame buffer
    let frame = &mut self.skinning_buffers[self.frame];
    if count == 0 {
        frame.ranges.clear();
        frame.ranges.resize_with(skins.len(), || SkinningRange { offset: 0, count: 0 });
        return Ok(());
    }
    let grow = count > frame.capacity;
    let capacity = if grow {
        let limit = self.instance.get_physical_device_properties(self.data.physical_device)
            .limits.max_storage_buffer_range as usize / matrix_size;
        anyhow::ensure!(count <= limit && count <= u32::MAX as usize,
            "Skinning matrices exceed storage buffer limits");
        count.max(frame.capacity.saturating_mul(2).min(limit))
    } else {
        frame.capacity
    };
    // Reserve before mapping so writes below cannot allocate.
    frame.ranges.reserve(skins.len().saturating_sub(frame.ranges.len()));
    let (buffer, memory) = if grow {
        // Allocate a host-visible SSBO for skinning matrices.
        // Grow the buffer only when its capacity is insufficient.
        buffer::create_buffer(
            &self.instance, &self.device, &self.data,
            (capacity * matrix_size) as vk::DeviceSize,
            vk::BufferUsageFlags::STORAGE_BUFFER,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?
    } else {
        (frame.buffer, frame.memory)
    };
    // Get pointer of memory allocated in vkDeviceMemory
    let mapped = match self.device.map_memory(memory, 0, bytes as u64, vk::MemoryMapFlags::empty()) {
        Ok(mapped) => mapped,
        Err(error) => {
            if grow {
                self.device.destroy_buffer(buffer, None);
                self.device.free_memory(memory, None);
            }
            return Err(error.into());
        }
    };
    frame.ranges.clear();
    let mut offset = 0usize;
    for skin in skins {
        // Byte copies do not require Matrix4 alignment in mapped memory.
        std::ptr::copy_nonoverlapping(
            skin.as_ptr().cast::<u8>(), mapped.cast::<u8>().add(offset * matrix_size),
            skin.len() * matrix_size,
        );
        frame.ranges.push(SkinningRange { offset: offset as u32, count: skin.len() as u32 });
        offset += skin.len();
    }
    self.device.unmap_memory(memory);
    // Update the descriptor set only when the SSBO is reallocated.
    // The shader accesses the skinning matrices through this descriptor set.
    if grow {
        // This frame's fence has completed. Other frame sets remain unchanged.
        let buffer_infos = [vk::DescriptorBufferInfo::builder()
            .buffer(buffer)
            .offset(0)
            .range((capacity * matrix_size) as vk::DeviceSize)];
        let write = vk::WriteDescriptorSet::builder()
            .dst_set(self.data.skinning_descriptor_sets[self.frame])
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&buffer_infos);
        self.device.update_descriptor_sets(&[write], &[] as &[vk::CopyDescriptorSet]);
        self.device.destroy_buffer(frame.buffer, None);
        self.device.free_memory(frame.memory, None);
        frame.buffer = buffer;
        frame.memory = memory;
        frame.capacity = capacity;
    }
    Ok(())
}
```


PipelineとShaderには以下のようにすることで、vertex shaderからDescriptor Setを通して、Skinning行列が格納されたBufferを参照する。

`skinned_pbr3d_pipeline`
```rust
    let set_layouts = &[
        data.pbr_global_descriptor_set_layout,
        data.pbr_material_descriptor_set_layout,
        data.light_descriptor_set_layout,
        data.skinning_descriptor_set_layout,
    ];
```

`skinned_pbr3d.vert`
```
layout(std430, set = 3, binding = 0) readonly buffer SkinningBuffer {
  mat4 jointMatrices[];
} skinning;
```

描画時には、`cmd_bind_descriptor_sets()`でSkinning用Descriptor Setをバインドする。また、各モデルインスタンスが使用するSkinning行列の開始位置と個数を、`cmd_push_constants()`を用いてShaderへ渡す。

Vertex Shaderでは、Push Constantsから取得した開始位置と、各頂点が保持するJoint IndexおよびWeightに基づいて、対応するSkinning行列を読み取り、頂点位置を変形する。

```rust
// Bind the skinning SSBO to descriptor set 3.
renderer.device.cmd_bind_descriptor_sets(
    command_buffer,
    vk::PipelineBindPoint::GRAPHICS,
    pipeline.layout,
    3,
    &[renderer.data.skinning_descriptor_sets[renderer.frame]],
    &[],
);

// Get the matrix range for this model instance.
let range = object.skin_index
    .and_then(|index| {
        renderer.skinning_buffers
            .get(renderer.frame)?
            .ranges.get(index)
    })
    .ok_or_else(|| anyhow!("Missing skinning range"))?;

// Store the matrix offset and count in push constants.
pbr_material.normal_params[2] = f32::from_bits(range.offset);
pbr_material.normal_params[3] = f32::from_bits(range.count);

let pbr_material_bytes = std::slice::from_raw_parts(
    &pbr_material as *const PbrMaterialPushConstants as *const u8,
    size_of::<PbrMaterialPushConstants>(),
);

// Send push constants to the shaders.
renderer.device.cmd_push_constants(
    command_buffer,
    pipeline.layout,
    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
    64,
    pbr_material_bytes,
);
```


# Morph Animation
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
   ├─ MorphComponent
   │  └─ weights (実行中に変更される)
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



Morph Targetsはデータのロード時にMeshと共に格納する。glTFでは、以下のようになっており、`primitives`フィールドに`targets`が含まれる。KaniVolcanoEngineでは、位置やインデックスと共に`target`を`Mesh`としてGPUのSSBOに確保する。ロード時にtargetを確保すれば十分であり、その後更新する必要はない。Entityの解放時も、いままでどおりMeshを解放すれば、自動的にtargetも解放される。
```jsonc
"meshes": [
    {
        "primitives": [
            {
                "attributes": {
                    "POSITION": 1 // accessors[1]
                },
                "indices": 0, // accessors[0]
                "targets": [
                    // morph target0
                    {
                        "POSITION": 2 // accessors[2]
                    },
                    // morph target1
                    {
                        "POSITION": 3 // accessors[3]
                    }
                ]
            }
        ],
        "weights": [0.0, 0.0]
    }
],
```


同じモデルを使用する3つのEntityが存在すると仮定する。
```rust
weights = [
    [0.5, 1.0], // Entity A
    [1.0, 0.0], // Entity B
    [0.0, 0.8], // Entity C
];
```

SSBOには以下のようなデータが格納される。これはCPUからデータをコピーしている。
```
[header[0], weights[0] ([0.5,1])],
[header[1], weights[1] ([1,0])],
[header[2], weights[2] ([0,0.8])],
...
```
各Entityは同じMeshを使用するが、Weightが異なるため、描画される形状も異なる。
シェーダーは各Entityが使用するweightsをSSBOから取得するために、Offsetを知る必要がある。

Skeletal AnimationではSkinning行列がSSBOに格納されていて、それを取得するためにPush ConstantsでOffsetとサイズを渡していた。Morph AnimationではPush ConstantsではなくDynamic Offsetで参照位置を取得する。

Push ConstantsはShaderにインデックスや行列、フラグなどを直接渡すために、`cmd_push_constants()`というVulkan APIを使用していた。アラインメントは4bytes単位であったり、容量の制限 (最低128bytes) という制限がある。

対して、Dynamic Offsetは、Shaderが読むBufferの参照開始位置を変更するために、`cmd_bind_descriptor_sets()`というVulkan APIを使用する。アラインメントはデバイスのBuffer Offset制約に従う。Dynamic Offsetを使用する場合、以下のように書ける。

```rust
device.cmd_bind_descriptor_sets(
    command_buffer,
    vk::PipelineBindPoint::GRAPHICS,
    pipeline_layout,
    4,
    &[descriptor_set],
    &[dynamic_offset],
);
```

Shader側は以下のような感じになる。
```
layout(std430, set = 4, binding = 0)
readonly buffer MorphWeights {
    float weights[];
} state;
```

Morph Animationでは、すでに128bytesを使用しているため、Dynamic Offsetを採用した。

## Shaderとの接続
Shaderから参照するためには、Descriptor Setを作成する必要がある。Descriptor Setとは、GPU上データの参照情報を保持するDescriptorをまとめたオブジェクトである。SSBOにデータを格納するだけでは、Shaderからデータを参照することはできないため、別途Descriptor Setを作成する必要がある。



`renderer.render()`では、




# Morph Animationの流れ
整理すると、targetはロード時に一度転送、weightsは毎フレーム転送し、descriptorで両方の参照先をshaderへ知らせる構成です。

まず、用語の役割を分けます。

| 用語 | 役割 |
|---|---|
| VkBuffer | サイズや用途を持つ、データの入れ物 |
| VkDeviceMemory | bufferのデータを実際に保存するメモリ |
| descriptor set | shaderが使うbufferと参照範囲を記録 |
| descriptor set layout | 各bindingにどの種類の参照を置くかを定義 |
| descriptor pool | descriptor setsの確保元 |
| dynamic offset | 描画ごとにweightの読み取り開始位置を切り替える値 |

① ロード時：target差分をGPUへ保存

glTFのprimitive.targets
  ↓ gltf_primitive_to_source()
Vec<MorphVertexData>（CPU）
  ↓ upload_morph_targets()
target用SSBO（GPU）
  ↓
Mesh.morphに管理情報を保存

upload_morph_targets()では、具体的に次を行います。

1. staging用のVkBufferを作成する。
2. HOST_VISIBLE | HOST_COHERENTなメモリを確保し、bufferへbindする。
3. そのメモリをmapし、CPUの差分配列をコピーする。
4. target用のVkBufferを作成する。用途はSTORAGE_BUFFER | TRANSFER_DST。
5. DEVICE_LOCALなメモリを確保し、target bufferへbindする。
6. GPUのコピー命令で、stagingからtargetへ転送する。
7. 転送完了後、stagingを解放する。

targetは固定データなので、この転送は毎フレーム行いません。

———

② spawn時：インスタンスのweightsを用意

node.weights → mesh.weights → 0
  ↓
MorphComponent.weights（CPU）

同じモデルを2体spawnしても、target bufferは共有し、weightsはそれぞれ独立して持ちます。

———

③ 毎フレーム：現在のweightsをGPUへコピー

MorphComponent.weights
  ↓ RenderSystemで対象nodeを収集
App::render()
  ↓ スライスの参照を渡す
renderer.render(window, &skins, &weights)
  ↓
upload_morph_weights()

upload_morph_weights()は、現在frameのGPU使用完了を待った後、描画ごとに次のデータを配置します。

共有weight buffer
├─ 描画Aのヘッダー＋weights
├─ 必要な余白
└─ 描画Bのヘッダー＋weights

ヘッダーにはvertex_count・target_countが入ります。

このbufferのメモリはHOST_VISIBLE | HOST_COHERENTなので、stagingを使わず、mapして直接コピーします。容量不足の場合だけbufferとメモリを作り直します。

配置した開始位置と長さは、MorphWeightRangeへ記録します。

———

④ descriptorに、2つのbufferを登録

weight転送の後に、prepare_morph_descriptors()を呼びます。

mesh・frame用のdescriptor set
├─ binding 0 → そのmeshのtarget buffer
└─ binding 1 → 現在frameの共有weight buffer

必要なsetがなければpoolから確保します。そして、update_descriptor_sets()で参照先を書き込みます。

ここではデータをコピーしません。bufferのハンドルと参照範囲を登録するだけです。

- 初回：target・weight両方を登録。
- weight buffer再確保時：weightの参照先を更新。
- bufferの中身だけ変わった場合：更新不要。

———

⑤ 描画時：参照する範囲を選び、shaderで計算

ここからは、まだ接続していない部分です。

pipeline layoutにmorph用layoutを追加し、commandで次をbindします。

そのmesh・frame用のdescriptor set
＋
その描画のMorphWeightRange.offset（dynamic offset）

例えば同じモデルのA・Bなら、

A：同じtarget buffer ＋ Aのweights開始位置
B：同じtarget buffer ＋ Bのweights開始位置

shaderは、選択されたヘッダーとweightsを読み、target差分を加算します。

変形後の位置
  = 基本位置
  + target[0]の位置差分 × weights[0]
  + target[1]の位置差分 × weights[1]
  + …

skinもあれば、この後にスキニングを適用します。

現在は①〜④まで実装済みです。残っているのは、⑤のpipeline・command・shaderへの接続です。 また、weightsを時間に応じて補間するAnimationSystem側の対応も、まだこれからです。
