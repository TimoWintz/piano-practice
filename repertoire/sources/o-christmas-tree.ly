\version "2.24.0"

%% Dotted rhythms; in the middle the hand moves up a step for the high D.
%% An arrangement for piano-practice, level 2: the melody needs a change of
%% hand position or a second line in the other hand. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "O Christmas Tree (O Tannenbaum)"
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
  f'8.-2 f'16 f'4. g'8-3 | a'8.-4 a'16 a'4. a'8 | g'8-3 a'-4 bes'4-5 e'-1 | g'4-3 f'-2 r8 c''-4 |
  c''8 a'-2 d''4.-5 c''8-4 | c''8 bes'-3 bes'4. bes'8 | bes'8 g'-1 c''4.-4 bes'8-3 | bes'8 a'-2 a'4 r8 c'-1 |
  f'8.-2 f'16 f'4. g'8-3 | a'8.-4 a'16 a'4. a'8 | g'8-3 a'-4 bes'4-5 e'-1 | g'4-3 f'2-2 |
  \bar "|."
}

lower = {
  \clef bass
  \key f \major
  \time 3/4
  \partial 4
  r4 |
  f,2.-5 | a,2.-3 | bes,2-2 c4-1 | c4-1 f,2-5 |
  f,2. | bes,2.-2 | c2.-1 | f,2.-5 |
  f,2. | a,2.-3 | bes,2-2 c4-1 | c4-1 f,2-5 |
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
