\version "2.24.0"

%% Faithful piano reduction of Tchaikovsky's celesta theme and pizzicato bass in E minor.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Dance of the Sugar Plum Fairy"
  composer = "Pyotr Ilyich Tchaikovsky"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key e \minor
  \time 2/4
  % Two-bar pizzicato intro, then celesta enters
  r2 | r2 |
  r8 g'16-. e'-. g'8-. fis'-. | dis'8-. e'-. d'16-. d'-. d'8-. | cis'16-. cis'-. cis'8-. c'16-. c'-. c'8-. | b8-. g'16-. g'-. g'8-. r |
  fis'16-. fis'-. fis'8-. e'16-. e'-. e'8-. | dis'8-. fis'-. e'16-. fis'-. dis'8-. | r8 g'16-. e'-. g'8-. fis'-. | dis'8-. e'-. b'4-. |
  % Lyrical staccato middle section
  b'8-. c''-. b'-. a'-. | g'8-. a'-. g'-. fis'-. | e'8-. fis'-. g'-. a'-. | b'4-. fis'-. |
  b'8-. c''-. b'-. a'-. | g'8-. fis'-. e'-. dis'-. | e'8-. g'-. b'-. e''-. | dis''4-. b'-. |
  % Return and delicate coda
  r8 g'16-. e'-. g'8-. fis'-. | dis'8-. e'-. d'16-. d'-. d'8-. | cis'16-. cis'-. cis'8-. c'16-. c'-. c'8-. | b8-. g'16-. g'-. g'8-. r |
  fis'16-. e'-. dis'-. fis'-. e'8-. g'-. | <g' b' e''>4-. r |
  \bar "|."
}

lower = {
  \clef bass
  \key e \minor
  \time 2/4
  e,8-5-. r b,8-2-. r | e,8-. r b,8-. r |
  e,8-. r b,8-. r | e,8-. r b,8-. r | a,8-. r e,8-. r | b,8-. r e,8-. r |
  b,8-. r c8-. r | b,,8-. r b,8-. r | e,8-. r b,8-. r | e,8-. r <g b>4-. |
  e,8-. <g b>-. b,8-. <fis a>-. | e,8-. <g b>-. b,8-. <fis a>-. | c8-. <e g>-. a,8-. <e a>-. | b,,8-. <fis a>-. b,4-. |
  e,8-. <g b>-. b,8-. <fis a>-. | c8-. <e g>-. b,,8-. <fis a>-. | e,8-. <g b>-. g,8-. <g b>-. | b,,8-. <fis a>-. b,4-. |
  e,8-. r b,8-. r | e,8-. r b,8-. r | a,8-. r e,8-. r | b,8-. r e,8-. r |
  b,,8-. <fis a>-. e,8-. <g b>-. | <e, b, e>4-. r |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 76 }
}
