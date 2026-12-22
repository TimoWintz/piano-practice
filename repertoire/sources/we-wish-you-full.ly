\version "2.24.0"

%% Full waltz-style piano arrangement with lively bass-chord accompaniment and harmonized melody.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "We Wish You a Merry Christmas (full)"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 3/4
  \partial 4
  d'4-1 |
  <d' g'>4-4 g'8 a'-5 g'-4 fis'-3 | <c' e'>4-2 <c' e'> <c' e'> | <e' a'>4-4 a'8 b'-5 a'-4 g'-3 | <d' fis'>4-2 d'-1 d' |
  <g' b'>4-3 b'8 c''-4 b'-3 a'-2 | <e' g'>4-4 <c' e'>-2 d'8-1 d' | <c' e'>4-2 <c' a'>-5 <c' fis'>-3 | <b g'>2-4 d'4-1 |
  <d' g'>4-4 <d' g'> <d' g'> | <d' fis'>2-3 <d' fis'>4 | <e' g'>4-4 <d' fis'>-3 <c' e'>-2 | <a d'>2-1 a'4-2 |
  <g' b'>4-3 <fis' a'>-2 <e' g'>-1 | <fis' d''>4-5 d'-1 d'8 d' | <c' e'>4-2 <e' a'>-5 <c' fis'>-3 | <b d' g'>2.-4 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 3/4
  \partial 4
  r4 |
  g,4-5 <g b> <g b> | c4-3 <g c'> <g c'> | a,4-4 <g a> <g a> | d4-2 <fis a> <fis a> |
  b,4-4 <fis b> <fis b> | c4-3 <g c'> <g c'> | a,4-4 d <a c'> | g,4-5 <g b> <g b> |
  g,4-5 <g b> <g b> | d4-2 <fis a> <fis a> | e4-2 <g b> <e g> | d4-3 <fis a> <fis a> |
  g,4-5 <g b> <g b> | d4-2 <fis a> <fis a> | c4-3 d <a c'> | g,4-5 <d g> <g,, g,> |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 120 }
}
