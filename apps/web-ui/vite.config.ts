import { defineConfig, type Plugin } from 'vite';

// luau-web 1.5.1's Asyncify loader includes the web worker path and embeds
// the Wasm bytes, but its environment assertion rejects even dedicated workers.
// Keep the VM inside the same disposable worker on WebKit without JSPI.
function luauWorker(): Plugin {
  return {
    name: 'luau-dedicated-worker',
    enforce: 'pre',
    transform(source, id) {
      if (!id.split('?')[0].endsWith('/luau-web/src/lib/Luau.Web.Asyncify.js')) return;
      const check = 'assert(!ENVIRONMENT_IS_WORKER,"worker environment detected';
      if (!source.includes(check)) this.error('Review worker support in the updated luau-web loader');
      return source.replace(check,
        'assert(!ENVIRONMENT_IS_WORKER || (typeof DedicatedWorkerGlobalScope !== "undefined" && globalThis instanceof DedicatedWorkerGlobalScope),"worker environment detected');
    },
  };
}

export default defineConfig({
  base: './',
  plugins: [luauWorker()],
  optimizeDeps: { exclude: ['luau-web'] },
  worker: { format: 'es', plugins: () => [luauWorker()], rollupOptions: { output: { inlineDynamicImports: true } } },
  build: { target: 'es2022' },
  server: {
    host: '127.0.0.1',
    port: 5174
  }
});
