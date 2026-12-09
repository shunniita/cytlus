// Req 4.1 / 4.2 differential check: start version vs current cytlusc over every tests/**/*.cyt,
// plus generated programs that use `Float` as a user trait or declaration name.
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');

const [repo, baseExe, newExe, scratch] = process.argv.slice(2);
const FLOAT_PATTERN = 'floating-point literal patterns are not supported';

function walk(dir, out) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (e.name.endsWith('.cyt')) out.push(p);
  }
  return out;
}

function run(exe, file, profile) {
  const args = profile === 'freestanding' ? ['--freestanding', path.basename(file)] : [path.basename(file)];
  const r = spawnSync(exe, args, { cwd: path.dirname(file), timeout: 60000 });
  if (r.error || r.signal || r.status === null) throw new Error(`${exe} ${file}: ${r.error || r.signal}`);
  return { code: r.status, out: r.stdout.toString('latin1'), err: r.stderr.toString('utf8') };
}

const FLOAT_NAMES = {
  'user_trait.cyt': `trait Float { fn scale(x: Self) -> i32; }
struct Meters { value: i32 }
impl Float for Meters { fn scale(x: Self) -> i32 { return x.value * 2; } }
fn apply<T: Float>(x: T) -> i32 { return Float::<T>::scale(x); }
fn main() -> i32 { return apply::<Meters>(Meters { value: 21 }); }
`,
  'struct_name.cyt': `struct Float { bits: u32 }
fn main() -> i32 { let f = Float { bits: 7 }; return f.bits as i32; }
`,
  'function_name.cyt': `fn Float() -> i32 { return 3; }
fn main() -> i32 { return Float(); }
`,
  'const_name.cyt': `const Float: i32 = 9;
fn main() -> i32 { return Float; }
`,
  // Control: must land in rejected_float_patterns, proving the classifier sees the change.
  'control_float_pattern.cyt': `fn main() -> i32 { let x: f64 = 0.5; return match (x) { 0.5 => 1, _ => 2 }; }
`,
};
const generated = path.join(scratch, 'float_names');
fs.mkdirSync(generated, { recursive: true });
for (const [name, source] of Object.entries(FLOAT_NAMES)) {
  const dir = path.join(generated, path.basename(name, '.cyt'));
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, name), source);
}

const files = walk(path.join(repo, 'tests'), []).concat(walk(generated, []));
const results = { compared: 0, identical: 0, rejected_float_patterns: [], other_differences: [] };
for (const file of files) {
  for (const profile of ['hosted', 'freestanding']) {
    const b = run(baseExe, file, profile), n = run(newExe, file, profile);
    results.compared++;
    if (b.code === n.code && b.out === n.out && b.err === n.err) { results.identical++; continue; }
    const rel = path.relative(repo, file);
    const errors = n.err.split('\n').filter((l) => l.startsWith('error:'));
    // Accepted before, now exactly the float-pattern diagnostic and nothing else.
    if (b.code === 0 && n.code === 1 && n.out === '' && errors.length > 0 && errors.every((l) => l.includes(FLOAT_PATTERN))) {
      results.rejected_float_patterns.push(`${profile} ${rel} (baseline exit ${b.code})`);
    } else {
      results.other_differences.push(`${profile} ${rel}`);
    }
  }
}
const control = results.rejected_float_patterns.filter((r) => r.includes('control_float_pattern'));
if (control.length !== 2) throw new Error(`control must be rejected in both profiles: ${control}`);
console.log(JSON.stringify(results, null, 1));
