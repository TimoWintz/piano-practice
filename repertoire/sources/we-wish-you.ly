\version "2.24.0"

%% Each line of the verse starts a step higher, so the hand moves up and back.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "We Wish You a Merry Christmas"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 3/4
  \partial 4
  d'4-1 |
  g'4-4 g'8 a'-5 g'-4 fis'-3 | e'4-2 e' e' | a'4-4 a'8 b'-5 a'-4 g'-3 | fis'4-2 d'-1 d' |
  b'4-3 b'8 c''-4 b'-3 a'-2 | g'4-4 e'-2 d'8-1 d' | e'4-2 a'-5 fis'-3 | g'2-4 d'4-1 |
  g'4-4 g' g' | fis'2-3 fis'4 | g'4-4 fis'-3 e'-2 | d'2-1 a'4-2 |
  b'4-3 a'-2 g'-1 | d''4-5 d'-1 d'8 d' | e'4-2 a'-5 fis'-3 | g'2.-4 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 3/4
  \partial 4
  r4 |
  g,2.-5 | c2.-2 | a,2.-4 | d2.-1 |
  b,2.-3 | c2.-2 | c4-2 d2-1 | g,2.-5 |
  g,2. | d2.-1 | c2.-2 | d2.-1 |
  g,2.-5 | d2.-1 | c4-2 d2-1 | g,2.-5 |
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
