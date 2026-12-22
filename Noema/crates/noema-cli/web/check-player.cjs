const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

// This fixture mirrors the CPU renderer's overlapping mesh and attached-curve
// tests at the browser ABI boundary. Each sampled pixel lies away from edges.
const viewport = [16, 16];
const outline = { kind: 'rect', rect: [0, 0, ...viewport], radius: 0 };
const mesh = vertices => ({ kind: 'mesh', vertices, faces: [[0, 1, 2]] });
const track = (id, layer, shape, color) => ({
  keys: [0, 1].map(time => ({
    time,
    draw: { id: { math_id: id, instance_path: id }, layer, shape, color, opacity: 1, semantic: id },
  })),
});
const red = [210, 60, 40, 255], blue = [38, 118, 228, 255], green = [42, 195, 128, 255];
const scene = {
  ir_schema_version: 1, dsl_version: '0.2', name: 'WASM depth regression', seed: 0,
  content_hash: '', font_manifest_sha256: '', viewport, background: [0, 0, 0, 255], duration: 1,
  beats: [], cues: [], phrase_barriers: [], camera_track: [], assets: {}, diagnostics: [],
  tracks: [
    track('panel', 0, outline, [20, 20, 20, 255]),
    track('front', 2, mesh([[5, 1, 0], [15, 1, 0], [5, 13, 0]]), blue),
    track('back', 3, mesh([[2, 2, 4], [14, 2, 4], [2, 14, 4]]), red),
    track('surface', 4, {
      kind: 'surface_curve', points: [[2, 5, 4], [12, 5, 4]], width: 2, depth_bias: 0.0001,
    }, green),
    track('hud', 5, outline, [255, 255, 255, 20]),
  ],
};

async function main() {
  const binary = fs.readFileSync(path.join(__dirname, 'player.wasm'));
  const { instance: { exports: player } } = await WebAssembly.instantiate(binary);
  const input = Buffer.from(JSON.stringify(scene));
  const address = player.reserve_scene(input.length);
  new Uint8Array(player.memory.buffer, address, input.length).set(input);
  assert(player.load_scene());
  const frame = player.render_at(0.5, 0, -1, ...viewport);
  assert(frame);
  const draws = JSON.parse(Buffer.from(player.memory.buffer, frame, player.frame_len()));
  assert.deepEqual(draws.map(draw => draw.id.math_id), ['panel', 'hud']);
  assert.equal(player.depth_index(), 1);
  const rgba = player.depth_ptr();
  assert(rgba);
  const at = (x, y) => Array.from(new Uint8Array(player.memory.buffer, rgba + (y * viewport[0] + x) * 4, 4));
  assert.deepEqual(at(0, 0), [0, 0, 0, 0]);
  assert.deepEqual(at(4, 3), red);
  assert.deepEqual(at(3, 5), green);
  assert.deepEqual(at(7, 5), blue);
  // A row-major rectangular grid with varying vertex albedo must survive
  // parsing, midpoint evaluation and the shared depth pass in the web player.
  const grid = {
    kind: 'grid', size: [3, 2],
    vertices: [[0, 0, 0], [8, 0, 0], [16, 0, 0], [0, 16, 0], [8, 16, 0], [16, 16, 0]],
    normals: Array(6).fill([0, 0, -1]),
    vertex_colors: Array(6).fill([50, 10, 220]),
  };
  const load = shape => {
    const input = Buffer.from(JSON.stringify({ ...scene, tracks: [track('grid', 1, shape, blue)] }));
    const ptr = player.reserve_scene(input.length);
    new Uint8Array(player.memory.buffer, ptr, input.length).set(input);
    assert(player.load_scene());
    assert(player.render_at(0.5, 0, -1, ...viewport));
    assert(player.depth_ptr());
    return Buffer.from(new Uint8Array(player.memory.buffer, player.depth_ptr(), 16 * 16 * 4));
  };
  const { size, ...meshData } = grid;
  const ref = load({ ...meshData, kind: 'lit_mesh', faces: [[0, 1, 3], [1, 4, 3], [1, 2, 4], [2, 5, 4]] });
  assert.equal(ref[3], 255);
  assert.deepEqual(load(grid), ref);
  console.log('Noema player depth, grid and HUD regression passed.');
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
