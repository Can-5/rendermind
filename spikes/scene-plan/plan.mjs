// Spike: does a local 7B model give usable coordinates, or only usable relations?
// Usage: node plan.mjs   (needs llama-server on 18431 with Qwen2.5-Coder-7B Q4_K_M)
const v = { type: 'array', items: { type: 'number' }, minItems: 3, maxItems: 3 };
const schema = { type: 'object', required: ['duration_s', 'objects', 'camera_move'], properties: {
  duration_s: { type: 'number' },
  objects: { type: 'array', minItems: 2, maxItems: 10, items: { type: 'object', required: ['id', 'kind', 'color', 'size_m', 'center_m', 'supported_by'],
    properties: { id: { type: 'string' }, kind: { type: 'string' }, color: { type: 'string' }, size_m: v, center_m: v, supported_by: { type: 'string' } } } },
  camera_move: { type: 'object', required: ['type', 'target'], properties: { type: { enum: ['static', 'push_in', 'pull_out', 'orbit', 'track'] }, target: { type: 'string' } } } } };
const prompts = [
  ['Create a red apple on a wooden table in a modern sunlit room. The camera slowly moves toward the apple. Generate a 5-second video.', 5, 'push_in'],
  ['A blue vase and a stack of three books on a white shelf. The camera circles the vase for 8 seconds.', 8, 'orbit'],
  ['Ahşap bir masanın üstünde beyaz bir fincan ve yanında gümüş bir kaşık. Kamera 6 saniye sabit dursun.', 6, 'static'],
  ['A cinematic 10-second scene of a red sports car driving through a rainy futuristic city.', 10, 'track']];
const sys = 'Plan a 3D scene as JSON. Metres, Y is up, floor is y=0. size_m is [width,height,depth], center_m is the centre of the object. supported_by is the id of the object it stands on, or "floor". The bottom of an object must touch the top of its support.';
let edges = 0, good = 0;
for (const seed of [1, 2]) for (const [p, dur, move] of prompts) {
  const t = Date.now();
  const r = await fetch('http://127.0.0.1:18431/v1/chat/completions', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ temperature: 0.2, seed, max_tokens: 1500, response_format: { type: 'json_schema', json_schema: { name: 'plan', strict: true, schema } }, messages: [{ role: 'system', content: sys }, { role: 'user', content: p }] }) });
  const j = await r.json(); let s; if (j.error) { console.log('SERVER', JSON.stringify(j.error).slice(0, 200)); continue; }
  const text = j.choices[0].message.content;
  try { s = JSON.parse(text); } catch { console.log('INVALID', p.slice(0, 40), j.choices[0].finish_reason, text.slice(0, 300)); continue; }
  const by = Object.fromEntries(s.objects.map(o => [o.id, o])); let bad = 0, dangling = 0;
  for (const o of s.objects) {
    const sup = by[o.supported_by]; if (!sup && o.supported_by !== 'floor') { dangling++; continue; }
    const top = sup ? sup.center_m[1] + sup.size_m[1] / 2 : 0, gap = o.center_m[1] - o.size_m[1] / 2 - top;
    const inside = !sup || [0, 2].every(i => Math.abs(o.center_m[i] - sup.center_m[i]) <= sup.size_m[i] / 2);
    edges++; if (Math.abs(gap) <= 0.01 && inside) good++; else bad++;
  }
  console.log(`seed ${seed} ${((Date.now() - t) / 1000).toFixed(1)}s duration ${s.duration_s === dur ? 'ok' : 'WRONG ' + s.duration_s} move ${s.camera_move.type === move ? 'ok' : 'WRONG ' + s.camera_move.type} | ` + s.objects.map(o => `${o.id}<-${o.supported_by}`).join(', ') + ` | wrong placement ${bad}, dangling ${dangling}`);
}
console.log(`placement by coordinates right: ${good}/${edges}`);
