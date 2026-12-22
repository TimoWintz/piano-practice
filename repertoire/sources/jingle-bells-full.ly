\version "2.24.0"

%% Complete verse and refrain with a stride-style left-hand accompaniment and harmonized refrain.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Jingle Bells (full)"
  composer = "James Lord Pierpont"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  % Verse: Dashing through the snow
  d'4-1 b'-5 a'-4 g'-3 | d'2.-1 d'8 d' | d'4-1 b'-5 a'-4 g'-3 | e'2.-2 r4 |
  e'4-1 c''-5 b'-4 a'-3 | fis'2.-2 r4 | d''4-5 d'' c''-4 a'-2 | b'2.-3 r4 |
  d'4-1 b'-5 a'-4 g'-3 | d'2.-1 d'8 d' | d'4-1 b'-5 a'-4 g'-3 | e'2.-2 e'4 |
  e'4-1 c''-5 b'-4 a'-3 | <fis' d''>4 <fis' d''> <fis' d''> <fis' d''> | <g' e''>4 <fis' d''> <e' c''> <d' a'> | <d' g'>2 <g' b' d''>2 |
  % Refrain: Jingle bells
  <g' b'>4-3 <g' b'> <g' b'>2 | <g' b'>4 <g' b'> <g' b'>2 | <g' b'>4 <b' d''>-5 g'4.-1 a'8-2 | <g' b'>1-3 |
  <a' c''>4-4 <a' c''> <a' c''>4. <a' c''>8 | <a' c''>4 <g' b'> <g' b'> <g' b'>8 <g' b'> | <g' b'>4 <fis' a'> <fis' a'> <g' b'> | <fis' a'>2 <g' b' d''>2 |
  <g' b'>4-3 <g' b'> <g' b'>2 | <g' b'>4 <g' b'> <g' b'>2 | <g' b'>4 <b' d''>-5 g'4.-1 a'8-2 | <g' b'>1-3 |
  <a' c''>4-4 <a' c''> <a' c''>4. <a' c''>8 | <a' c''>4 <g' b'> <g' b'> <g' b'>8 <g' b'> | <b' d''>4-5 <b' d''> <a' c''>-4 <fis' a'>-2 | <d' g'>2 <b d' g'>2 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  g,4-5 <g b> d,-5 <g b> | g,4 <g b> d, <g b> | g,4 <g b> b, <g b> | c4-4 <g c'> g, <g c'> |
  c4-4 <g c'> a, <e a c'> | d4-3 <fis a> a, <fis a> | d4 <fis a c'> a, <fis a c'> | g,4-5 <g b> d, <g b> |
  g,4-5 <g b> d, <g b> | g,4 <g b> d, <g b> | g,4 <g b> b, <g b> | c4-4 <g c'> g, <g c'> |
  c4-4 <g c'> a, <e a c'> | d4-3 <a c'> a, <a c'> | d4 <a c'> d, <fis a c'> | g,4-5 <g b> <g, d g>2 |
  g,4-5 <g b> d, <g b> | g,4 <g b> d, <g b> | g,4 <g b> d, <g b> | g,4 <g b> d, <g b> |
  c4-3 <g c'> g, <g c'> | g,4-5 <g b> d, <g b> | a,4-4 <e g cis'> a, <e g cis'> | d4-2 <fis a c'> d, <fis a c'> |
  g,4-5 <g b> d, <g b> | g,4 <g b> d, <g b> | g,4 <g b> d, <g b> | g,4 <g b> d, <g b> |
  c4-3 <g c'> g, <g c'> | g,4-5 <g b> d, <g b> | d4-2 <fis a c'> d, <fis a c'> | g,4-5 <d g> <g,, g,>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 116 }
}
