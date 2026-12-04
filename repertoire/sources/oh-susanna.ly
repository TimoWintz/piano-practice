\version "2.24.0"

%% The verse and the refrain. The right hand stretches its fifth finger up to A; in the refrain it moves up to F.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Oh! Susanna"
  composer = "Stephen Foster"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 4/4
  \partial 4
  c'8-1 d'-2 |
  e'4-3 g'-4 g'4. a'8-5 | g'4-4 e'-3 c'4.-1 d'8 | e'4 e' d' c' | d'2.-2 c'8-1 d' |
  e'4-3 g'-4 g'4. a'8-5 | g'4-4 e'-3 c'4.-1 d'8 | e'4 e' d' d' | c'2.-1 r4 |
  f'2-3 f' | a'4-5 a'2 a'4 | g'4-4 g' e'-2 c'-1 | d'2.-2 c'8-1 d' |
  e'4-3 g'-4 g'4. a'8-5 | g'4-4 e'-3 c'4.-1 d'8 | e'4 e' d' d' | c'2.-1 r4 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 4/4
  \partial 4
  r4 |
  c2-5 g-1 | c2 g | c2 e-3 | g1-1 |
  c2-5 g-1 | c2 g | g1 | c1-5 |
  f1-2 | f1 | c1-5 | g1-1 |
  c2-5 g-1 | c2 g | g1 | c1-5 |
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
