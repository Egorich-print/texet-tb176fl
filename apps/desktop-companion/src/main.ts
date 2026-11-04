import { mount } from 'svelte';
import App from './App.svelte';

// Svelte 5 mounts components with `mount()`; the Svelte 4 `new App({target})`
// form was removed, and using it leaves the page blank with a
// `component_api_invalid_new` error in the console.
const target = document.getElementById('app');
if (!target) {
	throw new Error('the #app mount point is missing from index.html');
}

export default mount(App, { target });
