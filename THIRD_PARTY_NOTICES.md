# Third-party notices

## Horizon (arsitektur engine voxel, Milestone 5)

Engine voxel Entrepreneur World di `crates/game/src/voxel.rs`
diport/diadaptasi dari arsitektur dan teknik **Horizon**, proyek
Rust yang diminta Fajar sebagai basis:

- Sumber: https://github.com/tr4m0ryp/Minecraft-rust.git
  (fork dari Horizon, https://github.com/horizon-rust/horizon)
- Lisensi: MIT, untuk karya asli proyek Horizon
  (Copyright (c) 2026 Ludovic Marie and the Horizon contributors).

Bagian Horizon yang dipelajari dan diadaptasi secara substansial
ke target WebAssembly macroquad:

| Teknik Horizon | Lokasi di Horizon | Adaptasi di Entrepreneur World |
| --- | --- | --- |
| Section/chunk meshing 16x16 | `crates/horizon-client-render/src/chunk.rs`, `mesher.rs` | Dunia 80x30x80 blok dibagi chunk 16x16; mesh dibangun sekali per chunk (`VoxelWorld::bangun_mesh`), 36 chunk, 35.267 muka terlihat |
| Neighbour face culling | `mesher.rs` (vanilla neighbour culling) | Muka hanya dikeluarkan bila tetangga tidak opak; muka di antara air/kaca sejenis di-cull (`tambah_blok`) |
| Bucket solid/translucent | `SectionMesh { solid, translucent, .. }` | Bucket opak dan translusen (air/kaca/daun/tanaman) digambar berurutan |
| Cardinal shading | `mesher/lighting.rs`: atas 1.0, bawah 0.5, utara/selatan 0.8, barat/timur 0.6 | Faktor yang sama dibakar ke warna vertex per muka |
| Smooth lighting / ambient occlusion | `mesher/lighting.rs` (`BlockModelLighter`) | AO per vertex dari blok sisi+sudut tetangga, diagonal quad dibalik mengikuti keseimbangan AO |
| Texture atlas / sprite layer | `crates/horizon-assets`, atlas di `horizon-client-render` | Satu atlas 31 tile; seluruh piksel 16x16 digambar prosedural orisinal di `piksel_tile` |
| Terrain generation bernoise | `crates/horizon-world/src/worldgen/` | Value-noise deterministik, perbukitan tepi, sungai berkelok, kolam, pantai pasir, salju di ketinggian |
| Collision blok / fisika entitas | `crates/horizon-world/src/collision.rs`, `block_collision.rs` | Collision AABB pemain per sumbu, gravitasi, lompat, step-assist satu blok |

Horizon adalah client native wgpu yang sangat besar dan membaca
aset dari salinan Minecraft milik pemain, sehingga crate-nya tidak
ditempel langsung ke browser. Tidak ada kode, aset, tekstur, data,
launcher, atau autentikasi Mojang/Microsoft/Horizon yang disalin
atau didistribusikan di proyek ini; dunia, tekstur, bangunan, dan
gameplay adalah orisinal Entrepreneur World (simulasi usaha
Samarinda). Teks lisensi MIT Horizon:

```
MIT License

Copyright (c) 2026 Ludovic Marie and the Horizon contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
