const profile = process.env.LIGHTHOUSE_PROFILE ?? 'mobile';
if (profile !== 'mobile' && profile !== 'desktop') {
  throw new Error('LIGHTHOUSE_PROFILE must be mobile or desktop');
}

const desktop = profile === 'desktop';
const origin = `http://127.0.0.1:${process.env.PORT || 4173}`;
const kibibyte = 1024;
const score = minScore => ['error', { minScore, aggregationMethod: 'median' }];
const budget = maxNumericValue => ['error', { maxNumericValue, aggregationMethod: 'median' }];

module.exports = {
  ci: {
    collect: {
      startServerCommand: 'npm run preview',
      url: ['/', '/lessons/', '/initiations/'].map(path => `${origin}${path}`),
      numberOfRuns: 3,
      settings: {
        ...(desktop ? { preset: 'desktop' } : {}),
        ...(process.getuid?.() === 0 ? { chromeFlags: '--no-sandbox' } : {}),
        onlyCategories: ['performance', 'accessibility', 'best-practices', 'seo'],
      },
    },
    assert: {
      assertions: {
        'categories:performance': score(desktop ? 0.98 : 0.95),
        'categories:accessibility': score(0.95),
        'categories:best-practices': score(1),
        'categories:seo': score(1),
        'first-contentful-paint': budget(1800),
        'largest-contentful-paint': budget(2500),
        'total-blocking-time': budget(200),
        'cumulative-layout-shift': budget(0.1),
        'resource-summary:document:size': budget(60 * kibibyte),
        'resource-summary:script:size': budget(45 * kibibyte),
        'resource-summary:stylesheet:size': budget(20 * kibibyte),
        'resource-summary:font:size': budget(75 * kibibyte),
        'resource-summary:image:size': budget((desktop ? 140 : 120) * kibibyte),
        'resource-summary:total:size': budget((desktop ? 220 : 180) * kibibyte),
      },
    },
    upload: {
      target: 'filesystem',
      outputDir: `lighthouse-reports/${profile}`,
    },
  },
};
