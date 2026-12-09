\version "2.24.0"

%% The left hand plays a bass note and a chord in each bar.
%% An arrangement for piano-practice, level 3: the left hand plays chords and
%% the right hand crosses or moves between positions. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Silent Night"
  composer = "Franz Xaver Gruber"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 6/8
  g'4.-3 a'8-4 g'4-3 | e'2.-1 | g'4.-3 a'8-4 g'4-3 | e'2.-1 |
  d''2-5 d''4 | b'2.-3 | c''2-4 c''4 | g'2.-1 |
  a'2-2 a'4 | c''4.-4 b'8-3 a'4-2 | g'4.-3 a'8-4 g'4-3 | e'2.-1 |
  a'2-2 a'4 | c''4.-4 b'8-3 a'4-2 | g'4.-3 a'8-4 g'4-3 | e'2.-1 |
  d''2-3 d''4 | f''4.-5 d''8-3 b'4-1 | c''2.-2 | e''2.-4 |
  c''4.-5 g'8-2 e'4-1 | g'4.-5 f'8-4 d'4-2 | c'2.-1 ~ | c'2. |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 6/8
  c4.-5 <e-3 g-1>4. | c4. <e g>4. | c4. <e g>4. | c4. <e g>4. |
  g,4.-5 <f-2 b-1>4. | g,4. <f b>4. | c4.-5 <e-3 g-1>4. | c4. <e g>4. |
  f,4.-5 <a-2 c'-1>4. | f,4. <a c'>4. | c4.-5 <e-3 g-1>4. | c4. <e g>4. |
  f,4.-5 <a-2 c'-1>4. | f,4. <a c'>4. | c4.-5 <e-3 g-1>4. | c4. <e g>4. |
  g,4.-5 <f-2 b-1>4. | g,4. <f b>4. | c4.-5 <e-3 g-1>4. | c4. <e g>4. |
  c4. <e g>4. | g,4.-5 <f-2 b-1>4. | c4.-5 <e-3 g-1>4. | <c e g>2. |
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
