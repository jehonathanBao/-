import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { readFileSync } from "node:fs";
import { chartCriticalResources } from './scripts/criticalChartResources.mjs';

const root = fileURLToPath(new URL(".", import.meta.url));
const apiProxyTarget = process.env.VITE_PROXY_API_TARGET || "http://127.0.0.1:3000";
const wsProxyTarget = process.env.VITE_PROXY_WS_TARGET || "ws://127.0.0.1:3000";
const operatorToken = process.env.OPERATOR_TOKEN || process.env.OPERATOR_API_TOKEN || "";

export default defineConfig({
  root,
  cacheDir: "node_modules/.vite",
  plugins: [react(), {
    name: "vela-critical-resources",
    apply: "build",
    transformIndexHtml(_page, context) {
      const html = readFileSync(new URL("./public/vela/index.html", import.meta.url), "utf8");
      const assets = [...new Set([...html.matchAll(/(?:src|href)="(\/vela\/assets\/[A-Za-z0-9_.-]+\.(?:js|css))"/g)].map((match) => match[1]))];
      if (!assets.length) throw new Error("Build Vela before building the monitor");
      const primary = chartCriticalResources(context.bundle);
      return [{ tag: "script", attrs: { "data-vela-critical": "" }, injectTo: "head-prepend", children:
        `if(location.pathname==="/binance-orderflow"){const c=new AbortController(),t=setTimeout(()=>c.abort(),8000),b={symbol:"BTCUSDT",interval:"1h",limit:150,startedAt:Date.now(),done:false};b.promise=fetch("/api/binance/orderflow?symbol=BTCUSDT&interval=1h&limit=150",{signal:c.signal,credentials:"same-origin",headers:{Accept:"application/json"}}).then(r=>{if(!r.ok)throw Error("Initial market unavailable");return r.json()}).finally(()=>clearTimeout(t));b.promise.catch(()=>{});window.__velaInitialMarket=b;for(const [urls,priority] of [[${JSON.stringify(primary)},"high"],[${JSON.stringify(assets)},"low"]]){for(const u of urls){const l=document.createElement("link");l.rel=u.endsWith(".js")?"modulepreload":"preload";if(u.endsWith(".css"))l.as="style";l.href=u;l.crossOrigin="anonymous";l.fetchPriority=priority;document.head.appendChild(l)}}}` }];
    },
  }, {
    name: "public-build-provenance",
    generateBundle() {
      const revision = process.env.VITE_GIT_SHA || "development";
      if (!/^(development|[a-f0-9]{40})$/.test(revision)) {
        throw new Error("Invalid public source revision");
      }
      this.emitFile({ type: "asset", fileName: "build-info.json",
        source: JSON.stringify({ sourceRevision: revision }) });
    },
  }],
  build: {
    rollupOptions: {
      input: {
        app: "index.html",
      },
      output: {
        manualChunks(id) {
          if (!id.includes("node_modules")) {
            return undefined;
          }
          if (id.includes("echarts") || id.includes("zrender")) return undefined;
          if (id.includes("react") || id.includes("react-dom") || id.includes("react-router")) {
            return "react-vendor";
          }
          return "vendor";
        },
      },
    },
  },
  test: {
    alias: {
      "@luxalgo/vela/workspace": fileURLToPath(new URL("./vela-chart/vendor/vela-0.8.4/src/workspace/index.ts", import.meta.url)),
      "@luxalgo/vela-pinets": fileURLToPath(new URL("./src/tests/fixtures/velaPineUnavailable.js", import.meta.url)),
    },
    environment: "jsdom",
    setupFiles: ["src/tests/networkBoundarySetup.js"],
  },
  server: {
    host: "0.0.0.0",
    watch: {
      usePolling: process.env.CHOKIDAR_USEPOLLING === "true",
    },
    proxy: {
      "/api/alt-anomaly": {
        target: process.env.VITE_ALT_ANOMALY_TARGET || "http://127.0.0.1:3011",
        changeOrigin: true,
      },
      "/api": {
        target: apiProxyTarget,
        changeOrigin: true,
        configure: (proxy) => {
          proxy.on("proxyReq", (proxyReq) => {
            proxyReq.removeHeader("origin");
            if (operatorToken) {
              proxyReq.setHeader("x-operator-api-token", operatorToken);
            }
          });
        },
      },
      "/ws": {
        target: wsProxyTarget,
        ws: true,
        changeOrigin: true,
        configure: (proxy) => {
          proxy.on("proxyReqWs", (proxyReq) => {
            if (operatorToken) {
              proxyReq.setHeader("x-operator-api-token", operatorToken);
            }
          });
        },
      },
    },
  },
});
