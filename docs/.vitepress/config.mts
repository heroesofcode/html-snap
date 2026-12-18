import { defineConfig } from 'vitepress'

export default defineConfig({
  title: 'html-snap',
  description: 'Snapshot tests for HTML pages, on desktop and mobile',
  base: '/html-snap/',
  cleanUrls: true,
  lastUpdated: true,
  head: [['link', { rel: 'icon', type: 'image/svg+xml', href: '/html-snap/logo.svg' }]],
  themeConfig: {
    logo: '/logo.svg',
    nav: [
      { text: 'Guide', link: '/guide/getting-started' },
      { text: 'API', link: 'https://docs.rs/html-snap' },
    ],
    sidebar: [
      {
        text: 'Guide',
        items: [
          { text: 'Getting started', link: '/guide/getting-started' },
          { text: 'Text snapshots', link: '/guide/text-snapshots' },
          { text: 'Django, React and other apps', link: '/guide/urls' },
          { text: 'Scenarios', link: '/guide/scenarios' },
          { text: 'Screenshots', link: '/guide/screenshots' },
          { text: 'Review changes', link: '/guide/review' },
          { text: 'CI', link: '/guide/ci' },
        ],
      },
    ],
    socialLinks: [{ icon: 'github', link: 'https://github.com/heroesofcode/html-snap' }],
    search: { provider: 'local' },
    editLink: {
      pattern: 'https://github.com/heroesofcode/html-snap/edit/main/docs/:path',
    },
    footer: {
      message: 'Released under the MIT License.',
    },
  },
})
