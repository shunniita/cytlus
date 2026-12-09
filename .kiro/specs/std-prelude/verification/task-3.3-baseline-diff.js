// Req 4.1 / 4.2 differential check: baseline (37c76e20) vs current cytlusc.
const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');

const [repo, baseExe, newExe, scratch] = process.argv.slice(2);
const STD_FUNCS = ['min', 'max', 'clamp', 'swap', 'is_some', 'is_none', 'is_ok', 'is_err', 'unwrap_or', 'ok_or', 'ok'];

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
  return { code: r.status, out: r.stdout.toString('latin1'), err: r.stderr.toString('utf8') };
}

// Full diagnostics with each `NAME:LINE` of the edited file mapped through `line`, and gutter line
// numbers dropped, so messages, columns and underlines must still agree after `import std;` moves.
const normalized = (err, name, line) => err
  .split('\n')
  .map((l) => l
    .split(`${name}:`)
    .map((part, i) => (i === 0 ? part : part.replace(/^\d+/, (n) => String(line(Number(n))))))
    .join(`${name}:`)
    .replace(/^\s*-->/, '-->')
    .replace(/^\s*\d*\s*\|/, '|'))
  .join('\n');
const same = (n) => n;

const mentionsStd = (s) => /\bstd\b/.test(s) || /\bchecked_[a-z]+\s*\(/.test(s);
const callsStdFunc = (s) => STD_FUNCS.some((f) => new RegExp(`std\\.${f}\\b`).test(s));
const IMPORT_STD = /^import std;\r?\n?/m;

function copyDir(dir, copy) {
  fs.mkdirSync(copy, { recursive: true });
  for (const n of fs.readdirSync(dir)) {
    const p = path.join(dir, n);
    if (fs.statSync(p).isFile()) fs.copyFileSync(p, path.join(copy, n));
  }
}

const files = walk(path.join(repo, 'tests'), []);
const results = { r41: 0, r41_import: 0, r42: 0, skipped: 0, failures: [] };
fs.mkdirSync(scratch, { recursive: true });

for (const file of files) {
  const dir = path.dirname(file);
  if (fs.existsSync(path.join(dir, 'std.cyt'))) { results.skipped++; continue; }
  const src = fs.readFileSync(file, 'utf8');
  const siblings = fs.readdirSync(dir).filter((n) => n.endsWith('.cyt')).map((n) => fs.readFileSync(path.join(dir, n), 'utf8'));
  for (const profile of ['hosted', 'freestanding']) {
    if (!siblings.some(mentionsStd)) {
      const b = run(baseExe, file, profile), n = run(newExe, file, profile);
      if (b.code !== n.code || b.out !== n.out || b.err !== n.err) results.failures.push(`4.1 ${profile} ${file}`);
      results.r41++;
      // Same program with `import std;` prepended, in an isolated copy of the directory.
      const copy = path.join(scratch, 'r41', String(results.r41));
      copyDir(dir, copy);
      const target = path.join(copy, path.basename(file));
      fs.writeFileSync(target, 'import std;\n' + src);
      const m = run(newExe, target, profile);
      const unshift = (line) => line - 1;
      if (m.code !== b.code || m.out !== b.out || normalized(m.err, path.basename(file), unshift) !== normalized(b.err, path.basename(file), same)) {
        results.failures.push(`4.1+import ${profile} ${file}`);
      }
      results.r41_import++;
    } else if (!callsStdFunc(src) && IMPORT_STD.test(src)) {
      // std users, sibling modules kept: baseline with the import vs current without it.
      const b = run(baseExe, file, profile);
      const withImport = run(newExe, file, profile);
      if (b.code !== withImport.code || b.out !== withImport.out || b.err !== withImport.err) results.failures.push(`4.2 explicit ${profile} ${file}`);
      const copy = path.join(scratch, 'r42', String(results.r42));
      copyDir(dir, copy);
      const target = path.join(copy, path.basename(file));
      fs.writeFileSync(target, src.replace(IMPORT_STD, ''));
      const n = run(newExe, target, profile);
      const importLine = src.slice(0, src.search(IMPORT_STD)).split('\n').length;
      const removed = (line) => (line > importLine ? line - 1 : line);
      if (b.code !== n.code || b.out !== n.out || normalized(b.err, path.basename(file), removed) !== normalized(n.err, path.basename(file), same)) {
        results.failures.push(`4.2 implicit ${profile} ${file}`);
      }
      results.r42++;
    }
  }
}
console.log(JSON.stringify({ ...results, failures: results.failures.length, list: results.failures.filter((f) => !f.includes('declaration_errors')) }, null, 1));
