// @ts-check
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import svelte from '@astrojs/svelte';
import remarkYamlJsonTabs from './plugins/remark-yaml-json-tabs.mjs';

/** The Pages path; llms.txt, the schema URLs and every link derive from it and `site`. */
const base = '/vc-rs';

const dir = (label, directory, collapsed = false) => ({ label, collapsed, items: [{ autogenerate: { directory } }] });

export default defineConfig({
  site: 'https://v007m.github.io',
  base,
  trailingSlash: 'always',
  markdown: { remarkPlugins: [remarkYamlJsonTabs] },
  redirects: {
    '/reference/data/fromregexp/': `${base}/reference/data/from-reg-exp/`,
    '/reference/config/vib-variables/': `${base}/reference/config/vc-variables/`,
    '/reference/config/defaults-concurrency/': `${base}/reference/config/limits/`,
    '/reference/config/defaults-per-host/': `${base}/reference/config/limits/`,
    '/reference/config/hooks/': `${base}/reference/config/limits/`,
    '/reference/syntax/keep/': `${base}/reference/syntax/cleanup-false/`,
    '/reference/syntax/standalone/': `${base}/reference/syntax/reuse-only/`,
    '/reference/syntax/provides/': `${base}/reference/syntax/saves/`,
    '/reference/syntax/size/': `${base}/reference/syntax/body-size/`,
    '/reference/pipes/json/': `${base}/reference/pipes/from-json/`,
    '/reference/pipes/json-string/': `${base}/reference/pipes/to-json/`,
    '/reference/pipes/base64/': `${base}/reference/pipes/to-base64/`,
    '/reference/lifecycle/provides/': `${base}/reference/lifecycle/saves/`,
    '/reference/load/checks/': `${base}/reference/load/expect/`,
    '/reference/load/id/': `${base}/reference/load/`,
    '/reference/auth/oauth2-refresh/': `${base}/reference/auth/oauth2-refresh-token/`,
    '/reference/matchers/size/': `${base}/reference/matchers/body-size/`,
  },
  integrations: [
    svelte(),
    starlight({
      title: 'Vibranium',
      description:
        'Vibranium (vc) is one fast engine for functional, contract and load tests of HTTP APIs, written as plain YAML in git.',
      logo: { src: './src/assets/logo.svg', replacesTitle: false },
      favicon: '/favicon.svg',
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/v007m/vc-rs' }],
      editLink: { baseUrl: 'https://github.com/v007m/vc-rs/edit/master/site/' },
      lastUpdated: true,
      customCss: [
        '@fontsource/jetbrains-mono/400.css',
        '@fontsource/jetbrains-mono/600.css',
        './src/styles/custom.css',
      ],
      components: {
        Header: './src/components/Header.astro',
        Hero: './src/components/landing/Hero.astro',
        PageTitle: './src/components/PageTitle.astro',
        Sidebar: './src/components/Sidebar.astro',
        Pagination: './src/components/Pagination.astro',
      },
      routeMiddleware: './src/routeData.ts',
      expressiveCode: {
        styleOverrides: {
          borderRadius: '0.625rem',
          codeFontSize: '0.875rem',
          codeLineHeight: '1.7',
          codePaddingBlock: '0.9rem',
          codePaddingInline: '1.1rem',
          frames: {
            frameBoxShadowCssValue: '0 8px 24px -16px rgb(0 0 0 / 0.45)',
            editorTabBarBorderBottomColor: 'transparent',
          },
        },
      },
      head: [
        { tag: 'link', attrs: { rel: 'alternate', type: 'text/plain', href: `${base}/llms.txt`, title: 'llms.txt' } },
      ],
      sidebar: [
        dir('Start here', 'start'),
        dir('Tutorial', 'tutorial'),
        { label: 'Playground', link: '/playground/' },
        dir('Walkthroughs', 'walkthroughs'),
        {
          label: 'Syntax reference',
          items: [
            { label: 'Keyword index', link: '/reference/' },
            { label: 'JSON Schemas', link: '/reference/schemas/' },
            { autogenerate: { directory: 'reference/syntax' } },
          ],
        },
        {
          label: 'Config & templates',
          items: [
            dir('Config', 'reference/config'),
            dir('Templates', 'reference/templates'),
            dir('Pipes', 'reference/pipes'),
            dir('Matchers', 'reference/matchers'),
          ],
        },
        {
          label: 'Lifecycle & data',
          items: [dir('Lifecycle', 'reference/lifecycle'), dir('Data', 'reference/data'), dir('Auth', 'reference/auth')],
        },
        dir('Load testing', 'reference/load'),
        dir('Plugins & alerts', 'reference/plugins'),
        dir('CLI', 'reference/cli'),
        dir('Guides', 'guides'),
        dir('Evaluating AI', 'ai'),
        dir('For AI agents', 'agents'),
        { label: 'Contributing', link: '/contributing/' },
        dir('Diagnostics', 'reference/diagnostics', true),
      ],
    }),
  ],
  vite: {
    resolve: {
      alias: { '~': fileURLToPath(new URL('./src', import.meta.url)) },
    },
    // The playground's editor loads in chunks under 500 kB: CodeMirror, the schema checks, the rest.
    build: {
      rolldownOptions: {
        output: {
          codeSplitting: {
            groups: [
              { name: 'codemirror', test: /node_modules[\\/](@codemirror|@lezer|style-mod|w3c-keyname|crelt)[\\/]/ },
              { name: 'schema', test: /node_modules[\\/](ajv|fast-uri|fast-deep-equal|json-schema-traverse|yaml)[\\/]/ },
            ],
          },
        },
      },
    },
  },
});
