\version "2.24.0"

%% Driving minor-key piano arrangement in E minor with crisp left-hand harmony and a rising refrain.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "God Rest Ye Merry, Gentlemen"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key e \minor
  \time 4/4
  \partial 4
  e'4-1 |
  <b e'>4-1 <e' b'>-5 <e' b'> <e' a'>-4 | <e' g'>4-3 <dis' fis'>-2 <b e'>-1 <b d'>-1 | <b e'>4-2 <b fis'>-3 <e' g'>-4 <e' a'>-5 | <dis' b'>2.-5 e'4-1 |
  <b e'>4-1 <e' b'>-5 <e' b'> <e' a'>-4 | <e' g'>4-3 <dis' fis'>-2 <b e'>-1 <b d'>-1 | <b e'>4-2 <b fis'>-3 <e' g'>-4 <e' a'>-5 | <dis' b'>2.-5 b'4-2 |
  <e' c''>4-3 <e' a'>-1 <e' b'>-2 <e' c''>-3 | <g' d''>4-4 <g' e''>-5 <g' b'>-3 <fis' a'>-2 | <e' g'>4-3 e'-1 <dis' fis'>-2 <e' g'>-3 | <e' a'>2-4 <e' g'>4-3 <e' a'>-4 |
  <g' b'>2-5 <g' c''>4-5 <g' b'>-4 | <g' b'>4-4 <e' a'>-3 <e' g'>-2 <dis' fis'>-1 | <b e'>2-2 g'8-4 fis'-3 e'4-2 | <e' a'>2-4 <e' g'>4-3 <e' a'>-4 |
  <g' b'>4-3 <g' c''>-4 <g' d''>-5 <g' e''>-5 | <g' b'>4-4 <fis' a'>-3 <e' g'>-2 <dis' fis'>-1 | <b e'>1-2 |
  \bar "|."
}

lower = {
  \clef bass
  \key e \minor
  \time 4/4
  \partial 4
  e,4 |
  e,4-5 <e g> g, <e g> | c4-3 <g b> e, <e g> | c4-3 <e g> b, <e g> | b,,4-5 <fis a> <b,, fis a> e, |
  e,4-5 <e g> g, <e g> | c4-3 <g b> e, <e g> | c4-3 <e g> a, <e a> | b,,4-5 <fis a> <b,, fis a> <g, g> |
  a,4-4 <e a> g, <e g> | b,4-3 <g b> c <g b> | e,4-5 <e g> b,, <fis a> | a,4-4 <e a> c <e a> |
  g,4-5 <g b> a, <e a> | b,4-4 <g b> b,, <fis a> | e,4-5 <e g> <e, g>2 | a,4-4 <e a> c <e a> |
  g,4-5 <g b> b, <g b> | c4-3 <g b> b,, <fis a> | <e,, b,, e,>1 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 108 }
}
