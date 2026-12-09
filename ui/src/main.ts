import './styles.css';
import { mount } from 'svelte';
import App from './App.svelte';
import { applyAppearance } from './lib/theme';

applyAppearance();
mount(App, { target: document.getElementById('app')! });
