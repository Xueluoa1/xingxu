// Export only numeric measurements and known scenario labels. Never publish the raw profile.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { measure } from './idle-profile.mjs';

const [input, electron, rust, output] = process.argv.slice(2);
assert.ok(output, 'node tests/release-comparison.mjs <profile.json> <electron.exe> <星叙.exe> <output.csv>');
const { metadata: m, rows } = JSON.parse(await readFile(input, 'utf8'));
assert.ok(m.installedCheck && m.isolatedMailAndClipboard && !m.controlOnly);
assert.ok([1, 2, 3].includes(m.rounds) && m.seconds === 16 && m.warmupMs === 14000 && m.settleMs === 6000);
assert.equal(m.widgets, 15);
assert.equal(Object.values(m.imageCounts).reduce((a, b) => a + b, 0), 6);
assert.equal(rows.length, 8 * m.rounds);
for (const [name, file] of Object.entries({ Electron: electron, Rust: rust })) {
  assert.equal(createHash('sha256').update(await readFile(file)).digest('hex'), m.hashes[name]);
}

const logical = rows[0].cpu.logical;
assert.ok(Number.isInteger(logical) && logical > 0);
const mean = (items, fn) => items.reduce((a, x) => a + fn(x), 0) / items.length;
const csv = ['engine,scenario,round,logical_processors,seconds,points,cpu_percent,private_working_set_MiB,private_bytes_MiB'];
const summary = [];
for (const [scenario, music, expanded] of [
  ['idle', false, false], ['expanded', false, true],
  ['music', true, false], ['musicExpanded', true, true],
]) {
  for (const engine of ['Electron', 'Rust']) {
    const group = rows.filter(r => r.music === music && r.expanded === expanded && r.engine === engine);
    assert.deepEqual(group.map(r => r.round).sort(), Array.from({ length: m.rounds }, (_, i) => i + 1));
    const values = group.map(r => {
      assert.ok(!r.controlCenter && !r.suppressed);
      if (music) assert.ok(r.cover && r.lyricLines === 80 && r.positionDelta > m.seconds / 2 && (!expanded || r.coverDecoded));
      const cpu = measure(r.points);
      assert.deepEqual(cpu, r.cpu);
      assert.equal(cpu.logical, logical);
      assert.ok(cpu.seconds >= m.seconds && cpu.changes === 0);
      assert.ok(r.points.every(p => p.logical === logical && p.byProcess[m.helperId]?.role === 'helper'));
      for (const { byProcess } of r.points) {
        const tree = Object.values(byProcess);
        assert.equal(tree.filter(p => p.role === 'host').length, 1);
        for (const child of tree) {
          assert.ok(BigInt(child.started) > 0n);
          if (child.role === 'host' || child.role === 'helper') continue;
          const parent = byProcess[child.parent];
          assert.ok(parent && BigInt(child.started) >= BigInt(parent.started), 'Reused parent PID');
        }
      }
      const ws = mean(r.points, p => p.treeMiB + p.helperMiB);
      const commit = mean(r.points, p => p.committedMiB);
      assert.ok(Math.abs(ws - r.resident) < 0.001 && Math.abs(commit - r.commit) < 0.001);
      const percent = (cpu.core + cpu.helper) / logical;
      csv.push([engine, scenario, r.round, logical, cpu.seconds.toFixed(3), r.points.length,
        percent.toFixed(5), ws.toFixed(3), commit.toFixed(3)].join(','));
      return { percent, ws, commit };
    });
    summary.push({
      scenario, engine,
      cpuPercent: mean(values, v => v.percent).toFixed(3),
      privateWorkingSetMiB: mean(values, v => v.ws).toFixed(1),
      privateBytesMiB: mean(values, v => v.commit).toFixed(1),
    });
  }
}
await writeFile(output, csv.join('\n') + '\n');
console.table(summary);
