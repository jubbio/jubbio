// Explicit list shared by both offline desktop packaging paths. Never pull
// additional artwork from the asset folder into a release implicitly.
module.exports = ['jubik', 'fasul', 'topalak'].flatMap(character =>
  ['wink', 'love', 'wow'].map(expression => character + '_' + expression + '.svg')
)
