\version "2.24.0"

%% French carol with full verse and both cascading Gloria sequences over a descending circle-of-fifths bass.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Angels We Have Heard on High"
  composer = "Traditional (French)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key f \major
  \time 4/4
  % Verse
  <f' a'>4-3 <f' a'> <f' a'> <f' c''>-5 | <f' c''>4.-5 <e' bes'>8-4 <f' a'>2-3 | <f' a'>4-3 <e' g'>-2 <f' a'> <f' c''>-5 | <f' a'>4.-3 <e' g'>8-2 <c' f'>2-1 |
  <f' a'>4-3 <f' a'> <f' a'> <f' c''>-5 | <f' c''>4.-5 <e' bes'>8-4 <f' a'>2-3 | <f' a'>4-3 <e' g'>-2 <f' a'> <f' c''>-5 | <f' a'>4.-3 <e' g'>8-2 <c' f'>2-1 |
  % First Gloria
  c''2-4 d''8-5 c'' bes' a' | bes'2-3 c''8-4 bes' a' g' | a'2-2 bes'8-3 a' g' f' | <e' g'>4.-3 c'8-1 c'2 |
  <c' f'>4-2 <e' g'>-3 <f' a'>-4 <f' bes'>-5 | <f' a'>2-4 <e' g'>2-3 |
  % Second Gloria
  c''2-4 d''8-5 c'' bes' a' | bes'2-3 c''8-4 bes' a' g' | a'2-2 bes'8-3 a' g' f' | <e' g'>4.-3 c'8-1 c'2 |
  <c' f'>4-2 <e' g'>-3 <f' a'>-4 <f' bes'>-5 | <f' a'>2-4 <e' g'>2-3 | <c' f' a'>2-4 <c' e' g'>2-3 | <c' f'>1-2 |
  \bar "|."
}

lower = {
  \clef bass
  \key f \major
  \time 4/4
  f,4-5 <f a> c <f a> | f,4 <f a> c <f a> | f,4 <f a> c <g bes> | c4 <g bes> <f, f a>2 |
  f,4-5 <f a> c <f a> | f,4 <f a> c <f a> | f,4 <f a> c <g bes> | c4 <g bes> <f, f a>2 |
  <f, c f a>2 <d, d f a>2 | <g, d g bes>2 <c, c e g>2 | <f, c f a>2 <bes,, bes, d f>2 | <c, c g>2 <c, g bes>2 |
  <a, c'>4 <g, bes> <f, a> <d, f> | <c, c'>2 <c, g bes>2 |
  <f, c f a>2 <d, d f a>2 | <g, d g bes>2 <c, c e g>2 | <f, c f a>2 <bes,, bes, d f>2 | <c, c g>2 <c, g bes>2 |
  <a, c'>4 <g, bes> <f, a> <bes, d'> | <c, c'>2 <c, g bes>2 | <f, a>2 <c, g bes>2 | <f,, c, f,>1 |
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
