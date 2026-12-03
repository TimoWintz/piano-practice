\version "2.24.0"

%% A round: the left hand enters two bars after the right, an octave lower. The right hand plays "ding, dang, dong" an octave up, so the hands never need the same key.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Frère Jacques"
  composer = "Traditional (French)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  
  c'4-1 d' e' c' | c' d' e' c' | e'-3 f' g'2 | e'4-3 f' g'2 |
  g'8-4 a'-5 g' f' e'4-2 c'-1 | g'8-4 a' g' f' e'4 c' | c''4-5 g'-1 c''2-5 | c''4 g' c''2 |
  c''4 g' c''2 | c''4 g' c''2 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  
  R1 | R1 | c4-5 d e c | c d e c |
  e4-3 f g2 | e4 f g2 | g8-2 a-1 g f e4-4 c-5 | g8-2 a g f e4 c |
  c4-1 g,-5 c2-1 | c4 g, c2 |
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
