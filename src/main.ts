import { createApp } from 'vue'
import { createRouter, createWebHashHistory } from 'vue-router'
import App from './App.vue'
import MainTabs from './MainTabs.vue'
import BankImport from './BankImport.vue'
import PracticeSession from './PracticeSession.vue'
import { initSettings } from './appState'
import { allowPageNavigation } from './navigation'
import './style.css'
import 'platform.css'

const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'home', component: MainTabs },
    { path: '/banks', name: 'banks', component: MainTabs },
    { path: '/me', name: 'me', component: MainTabs },
    { path: '/import', name: 'import', component: BankImport },
    { path: '/practice/:bank/:mode(ordered|random|wrong|favorites)', name: 'practice', component: PracticeSession },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})
router.beforeEach(allowPageNavigation)
void initSettings().then(() => createApp(App).use(router).mount('#app'))
