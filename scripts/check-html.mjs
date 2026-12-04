import { readdirSync, readFileSync } from 'node:fs';

let failed = false;
for (const name of readdirSync('src').filter((f) => f.endsWith('.html'))) {
  const html = readFileSync(`src/${name}`, 'utf8');
  const js = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]).join('\n');
  try {
    new Function(js);
  } catch (error) {
    console.error(`src/${name}: ${error.message}`);
    failed = true;
  }
}
process.exit(failed ? 1 : 0);
