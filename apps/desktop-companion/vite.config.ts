import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// The dev server's port is fixed: the Tauri shell's `devUrl` points at it,
// and a port that moved would silently leave the native window blank.
export default defineConfig({
	plugins: [svelte()],
	server: {
		port: 1420,
		strictPort: true,
	},
});
