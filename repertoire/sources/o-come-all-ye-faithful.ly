\version "2.24.0"

%% Full hymnal piano arrangement in G major with stately four-part harmony and grand chordal refrain.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "O Come, All Ye Faithful (Adeste Fideles)"
  composer = "John Francis Wade"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  \partial 4
  <d' g'>4-3 |
  <d' g'>2-3 <b d'>4-1 <d' g'>-3 | <d' a'>2-4 <a d'>2-1 | <d' b'>4-4 <d' a'>-3 <d' b'> <e' c''>-5 | <d' b'>2-4 <d' a'>4-3 <d' g'>-3 |
  <d' g'>2-3 <d' fis'>4-2 <cis' e'>-1 | <d' fis'>4-2 <d' g'>-3 <d' a'>-4 <d' b'>-5 | <d' fis'>2-3 <cis' e'>4.-2 d'8-1 | <a d'>2.-1 r4 |
  <g' d''>2-5 <g' c''>4-4 <g' b'>-3 | <g' c''>2-4 <g' b'>2-3 | <fis' a'>4-2 <g' b'>-3 <e' g'>-1 <e' a'>-3 | <d' fis'>4.-2 e'8-1 d'4 <d' g'>-3 |
  <d' g'>4-3 <c' fis'>-2 <d' g'> <d' a'>-4 | <d' g'>2-3 <b d'>4-1 <g' b'>-3 | <g' b'>4-3 <fis' a'>-2 <g' b'> <g' c''>-4 | <g' b'>2-3 <fis' a'>4-2 <g' b'>-3 |
  <g' c''>4-4 <g' b'>-3 <e' a'>-2 <e' g'>-1 | <d' fis'>2-2 <d' g'>4-3 <e' c''>-5 | <d' b'>2-4 <c' a'>4.-3 g'8-2 | <b d' g'>1-3 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  \partial 4
  <g, b>4 |
  <g, b>2 <g, g>4 <b, g> | <d, fis>2 <d, fis>2 | <g, g>4 <d, fis> <g, g> <c, g> | <g, g>2 <d, fis>4 <e, g> |
  <b, g>2 <a, a>4 <a, g> | <d, a>4 <b, g> <fis, a> <g, g> | <a, a>2 <a, g>4. <d, fis>8 | <d, fis>2. r4 |
  <g, b>2 <a, c'>4 <b, d'> | <c, c'>2 <g, d'>2 | <d, c'>4 <g, b> <c, c'> <a, c'> | <d, a>2 <d, fis>4 <g, b> |
  <g, b>4 <d, a> <g, b> <d, fis> | <g, b>2 <g, g>4 <g, d'> | <g, d'>4 <d, c'> <g, d'> <c, e'> | <g, d'>2 <d, c'>4 <g, d'> |
  <e, c'>4 <g, d'> <c, c'> <c, c'> | <d, c'>2 <b, g>4 <c, g> | <d, g>2 <d, fis>4. <g, g>8 | <g,, d, g,>1 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 96 }
}
