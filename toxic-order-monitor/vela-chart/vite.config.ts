import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';

const source = new URL('./vendor/vela-0.8.4/', import.meta.url);
const upstream = JSON.parse(readFileSync(new URL('UPSTREAM.json', source), 'utf8'));
if (upstream.commit !== '850fa1f431e2065e9b0074c4b0555a48a2999eaf') throw new Error('Vela source revision mismatch');
for (const [name, digest] of Object.entries(upstream.files)) {
  if (createHash('sha256').update(readFileSync(new URL(name, source))).digest('hex') !== digest) throw new Error('Vela source checksum mismatch: ' + name);
}
const alias = ['', '/workspace', '/plugin', '/ui', '/widget'].map((suffix) => ({
  find: new RegExp('^@luxalgo/vela' + suffix + '$'),
  replacement: fileURLToPath(new URL('src/' + (suffix ? suffix.slice(1) + '/index' : 'index') + '.ts', source)),
}));
// plugin.ts is a root entry; the other subpath entry points are directories.
alias.find((entry) => entry.find.test('@luxalgo/vela/plugin'))!.replacement = fileURLToPath(new URL('src/plugin.ts', source));
export default defineConfig({
  base: '/vela/', resolve: { alias },
  build: {
    outDir: '../public/vela', emptyOutDir: true, chunkSizeWarningLimit: 1800,
    rolldownOptions: { output: {
      strictExecutionOrder: true,
      codeSplitting: { groups: [{ name: 'vela-core', test: /vendor\/vela-0\.8\.4|node_modules\/@zag-js\//, minSize: 20000, maxSize: 260000, priority: 10 }] },
    } },
  },
});
