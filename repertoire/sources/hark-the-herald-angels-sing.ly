\version "2.24.0"

%% Mendelssohn's classic four-part Festgesang harmony adapted cleanly for solo piano in F major.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Hark! The Herald Angels Sing"
  composer = "Felix Mendelssohn"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key f \major
  \time 4/4
  c'4-1 <c' f'>-2 <c' f'>4. e'8-1 | <c' f'>4-2 <f' a'>-4 <f' a'> <e' g'>-3 | <f' c''>4-5 <f' c''> <f' c''>4. <g' bes'>8-4 | <f' a'>4-3 <e' g'>-2 <f' a'>2-3 |
  c'4-1 <c' f'>-2 <c' f'>4. e'8-1 | <c' f'>4-2 <f' a'>-4 <f' a'> <e' g'>-3 | <g' c''>4-5 <e' g'>-2 <d' g'>4. e'8-1 | <c' e'>4-2 <b d'>-1 c'2-1 |
  <f' c''>4-5 <f' c''> <f' c''> <c' f'>-1 | <f' bes'>4-4 <f' a'>-3 <f' a'> <e' g'>-2 | <f' c''>4-5 <f' c''> <f' c''> <c' f'>-1 | <f' bes'>4-4 <f' a'>-3 <f' a'> <e' g'>-2 |
  <f' d''>4-5 <f' d''> <f' d''> <f' c''>-4 | <f' bes'>4-3 <f' a'>-2 <f' bes'>2-3 | <e' g'>4-2 <f' a'>8 <g' bes'> <f' c''>4.-5 <c' f'>8-1 | <c' f'>4-2 <e' g'>-3 <f' a'>2-4 |
  <f' d''>4.-5 <f' d''>8 <f' d''>4 <f' c''>-4 | <f' bes'>4-3 <f' a'>-2 <f' bes'>2-3 | <e' g'>4-2 <f' a'>8 <g' bes'> <f' c''>4.-5 <c' f'>8-1 | <c' f'>4-2 <e' g'>-3 <c' f'>2-2 |
  \bar "|."
}

lower = {
  \clef bass
  \key f \major
  \time 4/4
  <f, a>4 <f, a> <f, a> <c, g> | <f, a>4 <f, c'> <c, c'> <c, c'> | <a, c'>4 <f, a> <g, bes> <c, c'> | <f, c'>4 <c, c'> <f, c'>2 |
  <f, a>4 <f, a> <f, a> <c, g> | <f, a>4 <f, c'> <c, c'> <c, c'> | <e, c'>4 <c, c'> <b,, g> <c, g> | <g, g>4 <g,, f> <c, e g>2 |
  <f, a>4 <f, a> <a, c'> <a, c'> | <bes, d'>4 <f, c'> <c, c'> <c, bes> | <f, a>4 <f, a> <a, c'> <a, c'> | <bes, d'>4 <f, c'> <c, c'> <c, bes> |
  <bes, d'>4 <bes, bes> <bes, bes> <a, c'> | <g, d'>4 <d, c'> <g, d'>2 | <c, c'>4 <c, c'> <f, a> <a, c'> | <bes, d'>4 <c, bes> <f, c'>2 |
  <bes, d'>4. <bes, bes>8 <bes, bes>4 <a, c'> | <g, d'>4 <d, c'> <g, d'>2 | <c, c'>4 <c, c'> <f, a> <a, c'> | <bes, d'>4 <c, bes> <f,, c, f,>2 |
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
