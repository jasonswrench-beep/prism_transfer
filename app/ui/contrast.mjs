// Checks the colors of every look against WCAG 2.1 AA: 4.5 to 1 for text, 3 to 1 for the edges of controls and focus.
//   node app/ui/contrast.mjs
import { readFileSync } from 'node:fs';
const css = readFileSync(new URL('./src/styles.css', import.meta.url), 'utf8');
const read = (head) => Object.fromEntries([...css.slice(css.indexOf(head)).split('}')[0].matchAll(/--([\w-]+): (#[0-9a-f]{6});/g)].map((m) => [m[1], m[2]]));
const light = read(':root {');
const looks = { light, dark: { ...light, ...read(":root[data-theme='dark']") }, contrast: { ...light, ...read(":root[data-theme='contrast']") } };
const lum = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)).reduce((a, c, i) => a + c * [0.2126, 0.7152, 0.0722][i], 0);
const ratio = (a, b) => ([a, b] = [lum(a), lum(b)].sort((x, y) => y - x), (a + 0.05) / (b + 0.05));
const text = [['navy-fg', 'navy'], ['accent-text', 'accent'], ['accent-text', 'accent-ink'], ['accent-ink', 'panel'], ['accent-ink', 'accent-bg'], ['lost', 'panel'], ['lost', 'bg']];
for (const b of ['bg', 'panel', 'hover', 'accent-bg', 'ok-bg', 'changed-bg', 'lost-bg', 'info-bg']) text.push(['text', b], ['muted', b]);
const edges = [['control', 'panel'], ['control', 'bg'], ['focus', 'panel'], ['focus', 'bg'], ['accent', 'panel'], ...['ok', 'changed', 'lost', 'info'].map((k) => [k, `${k}-bg`])];
let bad = 0;
for (const [name, c] of Object.entries(looks))
  for (const [pairs, need] of [[text, 4.5], [edges, 3]])
    for (const [a, b] of pairs)
      if (ratio(c[a], c[b]) < need) {
        bad++;
        console.log(`${name}: ${a} on ${b} is ${ratio(c[a], c[b]).toFixed(2)}, and needs ${need}`);
      }
console.log(bad ? `${bad} pairs are too weak` : `${Object.keys(looks).length} looks pass`);
process.exit(bad ? 1 : 0);
