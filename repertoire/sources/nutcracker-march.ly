\version "2.24.0"

%% Crisp piano reduction of Tchaikovsky's Nutcracker March in G major with triplet trumpet fanfares and playful staccato answer.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "March, from The Nutcracker"
  composer = "Pyotr Ilyich Tchaikovsky"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \major
  \time 4/4
  % Main trumpet fanfare (A)
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' e''>4-. <b' e''>-. |
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' fis''>4-. <b' d''>-. |
  <b' g''>8-. <a' fis''>-. <g' e''>-. <fis' d''>-. <e' c''>-. <d' b'>-. <c' a'>-. <b g'>-. |
  <d' fis' a'>4-. \tuplet 3/2 { <d' a'>8-. <d' a'>-. <d' a'>-. } <d' a'>4-. r |
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' e''>4-. <b' e''>-. |
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' fis''>4-. <b' d''>-. |
  <b' g''>8-. <a' fis''>-. <g' e''>-. <fis' d''>-. <g' e''>4-. <g' cis''>-. |
  <fis' a' d''>4-. \tuplet 3/2 { <fis' d''>8-. <fis' d''>-. <fis' d''>-. } <fis' d''>4-. r |
  % Playful staccato middle section (B)
  b'8-. c''-. d''-. e''-. fis''4-. d''-. |
  g''8-. fis''-. e''-. d''-. e''4-. c''-. |
  a'8-. b'-. c''-. d''-. e''4-. c''-. |
  d''8-. c''-. b'-. a'-. b'4-. g'-. |
  b'8-. cis''-. dis''-. e''-. fis''4-. dis''-. |
  e''8-. dis''-. e''-. fis''-. g''4-. e''-. |
  d''8-. c''-. b'-. a'-. g'-. fis'-. e'-. d'-. |
  <c' fis' a'>4-. \tuplet 3/2 { <c' d' a'>8-. <c' d' a'>-. <c' d' a'>-. } <c' d' a'>4-. r |
  % Triumphant return (A')
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' e''>4-. <b' e''>-. |
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' fis''>4-. <b' d''>-. |
  <b' g''>8-. <a' fis''>-. <g' e''>-. <fis' d''>-. <e' c''>-. <d' b'>-. <c' a'>-. <b g'>-. |
  <d' fis' a'>4-. \tuplet 3/2 { <d' a'>8-. <d' a'>-. <d' a'>-. } <d' a'>4-. r |
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' e''>4-. <b' e''>-. |
  <b' d''>4-. \tuplet 3/2 { <b' d''>8-. <b' d''>-. <b' d''>-. } <b' g''>4-. <b' d''>-. |
  <c'' e''>4-. <a' c''>-. <g' b'>-. <fis' a'>-. |
  <d' g' b'>4-. \tuplet 3/2 { <d' g'>8-. <d' g'>-. <d' g'>-. } <d' g' b'>4-. r |
  \bar "|."
}

lower = {
  \clef bass
  \key g \major
  \time 4/4
  g,4-. <g b>-. e,4-. <g b>-. |
  b,,4-. <fis b>-. b,4-. <fis b>-. |
  e,4-. <g b>-. c4-. <e g>-. |
  d,4-. \tuplet 3/2 { d8-. d-. d-. } d4-. r |
  g,4-. <g b>-. e,4-. <g b>-. |
  b,,4-. <fis b>-. b,4-. <fis b>-. |
  e,4-. <g b>-. a,4-. <e g a>-. |
  d,4-. \tuplet 3/2 { d8-. d-. d-. } d4-. r |
  g,4-. <g b>-. d,4-. <fis a>-. |
  e,4-. <g b>-. c4-. <e g>-. |
  a,4-. <e a>-. c4-. <e a>-. |
  d,4-. <fis a>-. g,4-. <g b>-. |
  b,,4-. <fis a>-. b,4-. <fis a>-. |
  e,4-. <g b>-. e,4-. <g b>-. |
  c4-. <e g>-. a,4-. <e g>-. |
  d,4-. \tuplet 3/2 { d8-. d-. d-. } d4-. r |
  g,4-. <g b>-. e,4-. <g b>-. |
  b,,4-. <fis b>-. b,4-. <fis b>-. |
  e,4-. <g b>-. c4-. <e g>-. |
  d,4-. \tuplet 3/2 { d8-. d-. d-. } d4-. r |
  g,4-. <g b>-. e,4-. <g b>-. |
  b,,4-. <fis b>-. g,4-. <g b>-. |
  c4-. <e a>-. d,4-. <fis a>-. |
  g,4-. \tuplet 3/2 { g,8-. g,-. g,-. } <g,, d, g,>4-. r |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 120 }
}
