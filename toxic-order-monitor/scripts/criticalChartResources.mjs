// Follow Rollup's real static graph; dynamic indicator engines stay demand loaded.
export function chartCriticalResources(bundle) {
  const route = Object.entries(bundle).find(([, chunk]) => chunk.type === 'chunk'
    && chunk.facadeModuleId?.replaceAll('\\', '/').endsWith('/src/pages/BinanceOrderflowRoute.jsx'));
  if (!route) throw new Error('Chart route missing from production bundle');
  const assets = new Set();
  const add = (file) => {
    if (!/^assets\/[A-Za-z0-9_.-]+\.(?:js|css)$/.test(file)) throw new Error('Unsafe chart resource path');
    if (assets.has(file)) return;
    assets.add(file);
    const chunk = bundle[file];
    if (!chunk || chunk.type !== 'chunk') throw new Error('Static chart chunk missing: ' + file);
    for (const dependency of chunk.imports || []) add(dependency);
    for (const css of chunk.viteMetadata?.importedCss || []) {
      if (!/^assets\/[A-Za-z0-9_.-]+\.css$/.test(css)) throw new Error('Unsafe chart CSS path');
      assets.add(css);
    }
  };
  add(route[0]);
  return [...assets].map((file) => '/' + file);
}
