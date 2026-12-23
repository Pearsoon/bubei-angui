import { createApp } from 'vue'
import { createRouter, createWebHashHistory } from 'vue-router'
import App from './App.vue'
import Home from './Home.vue'
import Practice from './Practice.vue'
import { initSettings } from './appState'
import './style.css'
import 'platform.css'

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'home', component: Home },
    { path: '/banks', name: 'banks', component: Home },
    { path: '/me', name: 'me', component: Home },
    { path: '/import', name: 'import', component: () => import('./Import.vue') },
    { path: '/practice/:bank/:mode(ordered|random|wrong|favorites)', name: 'practice', component: Practice },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})
void initSettings().then(() => createApp(App).use(router).mount('#app'))
