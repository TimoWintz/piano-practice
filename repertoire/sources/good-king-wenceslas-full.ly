\version "2.24.0"

%% Full four-part hymnal piano texture in G major with chords in both hands.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Good King Wenceslas (full)"
  composer = "Traditional (Finnish)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  <d' g'>4-4 <d' g'> <d' g'> <d' a'>-5 | <d' g'>4-4 <b g'> <a d'>2-1 | <c' e'>4-2 <b d'>-1 <c' e'> <c' fis'>-3 | <b g'>2-4 <b g'>2 |
  <d' g'>4-4 <d' g'> <d' g'> <d' a'>-5 | <d' g'>4-4 <b g'> <a d'>2-1 | <c' e'>4-2 <b d'>-1 <c' e'> <c' fis'>-3 | <b g'>2-4 <b g'>2 |
  <g' d''>4-5 <g' c''>-4 <g' b'>-3 <fis' a'>-2 | <g' b'>4-4 <fis' a'>-3 <d' g'>2-2 | <c' e'>4-2 <b d'>-1 <c' e'> <c' fis'>-3 | <b g'>2-4 <b g'>2 |
  <b d'>4-1 <b d'> <c' e'>-2 <c' fis'>-3 | <d' g'>4-4 <d' g'> <d' a'>2-5 | <g' d''>4-5 <g' c''>-4 <g' b'>-3 <fis' a'>-2 | <d' g'>2-3 <e' g' c''>2-5 | <b d' g'>1-4 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  <g, b>4-5 <g, b> <b, g> <c fis> | <b, g>4 <e, g> <fis, d>2 | <c, g>4 <g, g> <a, a> <d, a> | <g, d>2 <g, d>2 |
  <g, b>4-5 <g, b> <b, g> <c fis> | <b, g>4 <e, g> <fis, d>2 | <c, g>4 <g, g> <a, a> <d, a> | <g, d>2 <g, d>2 |
  <g, b>4-5 <e, c'> <g, d'> <d, c'> | <g, d'>4 <d, c'> <e, b>2 | <c, g>4 <g, g> <a, a> <d, a> | <g, d>2 <g, d>2 |
  <g, g>4-5 <b, g> <c g> <a, a> | <b, g>4 <e, g> <d, fis>2 | <b, g>4 <c g> <d g> <d, c'> | <e, b>2 <c, g>2 | <g,, d, g,>1 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 104 }
}
