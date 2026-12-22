\version "2.24.0"

%% Full 16-bar AABA arrangement in F major with festive chords and a C-major B section.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Deck the Halls (full)"
  composer = "Traditional (Welsh)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key f \major
  \time 4/4
  <f' c''>4.-5 bes'8-4 <f' a'>4-3 <e' g'>-2 | <c' f'>4-1 <e' g'> <f' a'> <c' f'> | <e' g'>8 a' <g' bes'> g' <f' a'>4. <e' g'>8 | <c' f'>4 <c' e'> <c' f'>2 |
  <f' c''>4.-5 bes'8-4 <f' a'>4-3 <e' g'>-2 | <c' f'>4-1 <e' g'> <f' a'> <c' f'> | <e' g'>8 a' <g' bes'> g' <f' a'>4. <e' g'>8 | <c' f'>4 <c' e'> <c' f'>2 |
  <e' g'>4.-2 <f' a'>8-3 <g' bes'>4-4 <e' g'>-2 | <f' a'>4.-3 <g' bes'>8-4 <a' c''>4-5 <e' g'>-2 | <f' a'>8-2 b'-3 <g' c''>4-4 <a' d''>8-4 e''-5 <a' f''>4-5 | <g' e''>4-4 <f' d''>-3 <e' c''>2-2 |
  <f' c''>4.-5 bes'8-4 <f' a'>4-3 <e' g'>-2 | <c' f'>4-1 <e' g'> <f' a'> <c' f'> | <bes' d''>8-5 <bes' d''> <bes' d''> <bes' d''> <a' c''>4.-4 <g' bes'>8-3 | <f' a'>4-2 <e' g'>-2 <c' f'>2-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key f \major
  \time 4/4
  f,4-5 <f a> c,-5 <f a> | f,4 <f a> c, <f a> | c4-3 <g bes> f,-5 <f a> | bes,4-4 <f bes> <f, f a>2 |
  f,4-5 <f a> c, <f a> | f,4 <f a> c, <f a> | c4-3 <g bes> f,-5 <f a> | bes,4-4 <g bes> <f, f a>2 |
  c4-3 <g bes> g, <g bes> | f,4-5 <f a> c <g bes> | f,4-5 <f a> e, <g c'> | g,4-5 <g b> <c g c'>2 |
  f,4-5 <f a> c, <f a> | f,4 <f a> a, <f a> | bes,4-4 <f bes> c-3 <f a> | c4-3 <g bes> <f, c f>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 112 }
}
