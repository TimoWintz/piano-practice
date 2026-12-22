\version "2.24.0"

%% Full verse in E minor with rolling waltz accompaniment moving into the bright G-major chorus.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "We Three Kings of Orient Are"
  composer = "John Henry Hopkins Jr."
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key e \minor
  \time 3/4
  % Verse (E minor)
  <e' b'>2-5 a'4-4 | <e' g'>2-3 e'4-1 | <dis' fis'>4-2 g'-3 fis'-2 | <b e'>2.-1 |
  <e' b'>2-5 a'4-4 | <e' g'>2-3 e'4-1 | <dis' fis'>4-2 g'-3 fis'-2 | <b e'>2.-1 |
  <e' g'>2-2 g'4 | <e' a'>2-3 a'4 | <g' b'>2-4 b'4 | <g' d''>4-5 c''-4 b'-3 |
  <e' a'>4-2 b'-3 a'-2 | <e' g'>2-2 <dis' fis'>4-1 | <b e'>2.-2 | <d' fis'>2.-3 |
  % Chorus (G major)
  <d' g'>2-3 <d' g'>4 | <d' g'>2 <b d'>4-1 | <e' g'>2-3 <c' e'>4-2 | <d' g'>2.-3 |
  <d' g'>2-3 <d' g'>4 | <d' g'>2 <b d'>4-1 | <e' g'>2-3 <c' e'>4-2 | <d' g'>2.-3 |
  <d' g'>2-2 <d' g'>4 | <fis' a'>2-3 <g' b'>4-4 | <g' c''>2-5 <g' b'>4-4 | <fis' a'>2-3 <g' b'>4-4 |
  <d' g'>2-3 <d' g'>4 | <d' g'>2 <b d'>4-1 | <e' g'>2-3 <c' e'>4-2 | <b d' g'>2.-3 |
  \bar "|."
}

lower = {
  \clef bass
  \key e \minor
  \time 3/4
  e,4-5 <e g> <e g> | e,4 <e g> <e g> | b,,4-5 <fis a> <fis a> | e,4-5 <e g> <e g> |
  e,4-5 <e g> <e g> | e,4 <e g> <e g> | b,,4-5 <fis a> <fis a> | e,4-5 <e g> <e g> |
  e,4-5 <e g> <e g> | a,4-4 <e a> <e a> | g,4-5 <g b> <g b> | g,4 <g b> <g b> |
  a,4-4 <e a> <e a> | b,,4-5 <fis a> <fis a> | e,4-5 <e g> <e g> | d,4-5 <fis a> <fis a> |
  g,4-5 <g b> <g b> | g,4 <g b> <g b> | c4-3 <g c'> <g c'> | g,4-5 <g b> <g b> |
  g,4-5 <g b> <g b> | g,4 <g b> <g b> | c4-3 <g c'> <g c'> | g,4-5 <g b> <g b> |
  g,4-5 <g b> <g b> | d4-2 <fis a> <g b> | c4-3 <g c'> <g b> | d4-2 <fis a> <g b> |
  g,4-5 <g b> <g b> | g,4 <g b> <g b> | c4-3 <g c'> <g c'> | <g,, d, g,>2. |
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
