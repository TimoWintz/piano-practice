\version "2.24.0"

%% Ah, vous dirai-je, maman. The melody spans six notes: the fifth finger reaches up to A.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Twinkle, Twinkle, Little Star"
  composer = "Traditional (French)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  
  c'4-1 c' g'-4 g' | a'-5 a' g'2-4 | f'4-4 f' e'-3 e' | d'-2 d' c'2-1 |
  g'4-5 g' f'-4 f' | e'-3 e' d'2-2 | g'4-5 g' f'-4 f' | e'-3 e' d'2-2 |
  c'4-1 c' g'-4 g' | a'-5 a' g'2-4 | f'4-4 f' e'-3 e' | d'-2 d' c'2-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  
  c1-5 | f2-2 c-5 | f2-2 c-5 | g2-1 c-5 |
  e2-3 f-2 | c2-5 g-1 | e2-3 f-2 | c2-5 g-1 |
  c1-5 | f2-2 c-5 | f2-2 c-5 | g2-1 c-5 |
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
