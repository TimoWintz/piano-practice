\version "2.24.0"

%% Full 16-bar AABA arrangement in F major with rich chordal and broken-chord left-hand accompaniment.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "O Christmas Tree (full)"
  composer = "Traditional (German)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key f \major
  \time 3/4
  \partial 4
  c'4-1 |
  <c' f'>8.-2 f'16 <c' f'>4 <e' g'>-3 | <f' a'>8.-4 a'16 <f' a'>4. <f' a'>8 | <e' g'>8-3 a' <g' bes'>4-5 <c' e'>-1 | <e' g'>4-3 <c' f'>-2 c'-1 |
  <c' f'>8.-2 f'16 <c' f'>4 <e' g'>-3 | <f' a'>8.-4 a'16 <f' a'>4. <f' a'>8 | <e' g'>8-3 a' <g' bes'>4-5 <c' e'>-1 | <e' g'>4-3 <c' f'>-2 c''8-5 a'-3 |
  <f' d''>4.-5 c''8-4 <f' c''>8 bes'-3 | <f' bes'>2-3 bes'8-4 g'-2 | <e' c''>4.-5 bes'8-4 <e' bes'>8 a'-3 | <f' a'>2-3 c'4-1 |
  <c' f'>8.-2 f'16 <c' f'>4 <e' g'>-3 | <f' a'>8.-4 a'16 <f' a'>4. <f' a'>8 | <e' g'>8-3 a' <g' bes'>4-5 <c' e'>-1 | <e' g'>4-3 <c' f'>2-2 |
  \bar "|."
}

lower = {
  \clef bass
  \key f \major
  \time 3/4
  \partial 4
  r4 |
  f,4-5 <f a> <c g bes> | f,4 <f a> <d f a> | c4-3 <g bes> <c g bes> | c4 <g bes> <f, f a> |
  f,4-5 <f a> <c g bes> | f,4 <f a> <d f a> | c4-3 <g bes> <c g bes> | c4 <g bes> <f, f a> |
  bes,4-4 <f bes> <f bes> | g,4-5 <f bes> <g bes> | c4-3 <g bes> <g bes> | f,4-5 <f a> <f a> |
  f,4-5 <f a> <c g bes> | f,4 <f a> <d f a> | c4-3 <g bes> <c g bes> | c4 <f, c f>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 92 }
}
