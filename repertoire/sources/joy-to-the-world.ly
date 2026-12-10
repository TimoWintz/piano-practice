\version "2.24.0"

%% The right hand plays a falling scale with the third finger over the thumb; the left hand plays two-note chords.
%% An arrangement for piano-practice, level 3: the left hand plays chords and
%% the right hand crosses or moves between positions. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Joy to the World"
  composer = "Lowell Mason"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  c''4-5 b'8.-4 a'16-3 g'4.-2 f'8-1 | e'4-3 d'-2 c'4.-1 g'8-2 | a'4.-3 a'8 b'4.-4 b'8 | c''2.-5~ c''8 c'' |
  c''8-5 b'-4 a'-3 g'-2 g'8.-3 f'16-2 e'8-1 c''-5 | c''8 b' a' g' g'8.-3 f'16-2 e'8-1 e'-2 |
  e'8-2 e' e' e'16 f'-3 g'4.-4 f'16-3 e'-2 | d'8-1 d' d' d'16 e'-2 f'4.-3 e'16-2 d'-1 |
  c'8-1 c''4-5 a'8-3 g'8.-2 f'16-1 e'8-3 f'-4 | e'4-3 d'-2 c'2-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  <c-5 g-1>1 | <c-5 g-1>4 <b,-5 f-2>4 <c-5 e-3>2 | <f-2 a-1>2 <g,-5 f-1>2 | <c-5 g-1>1 |
  <c g>2 <c-5 e-3>2 | <c-5 g-1>2 <c-5 e-3>2 |
  <c-5 g-1>2 <c e>2 | <g,-5 f-1>1 |
  <c-5 g-1>2 <f-2 a-1>2 | <g,-5 c-4>4 <g,-5 b,-4>4 <c-5 e-3>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 90 }
}
