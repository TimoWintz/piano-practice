\version "2.24.0"

%% Iconic 4-note ostinato in G minor building through descending bass chords, a high bell climax, and a left-hand ostinato passage.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Carol of the Bells (Shchedryk)"
  composer = "Mykola Leontovych"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key g \minor
  \time 3/4
  % Opening ostinato
  bes'4-3 a'8-2 bes'-3 g'4-1 | bes'4 a'8 bes' g'4 | bes'4 a'8 bes' g'4 | bes'4 a'8 bes' g'4 |
  % Harmonized ostinato over descending bass
  <g' bes'>4-3 <fis' a'>8 <g' bes'> <d' g'>4-1 | <g' bes'>4 <fis' a'>8 <g' bes'> <d' g'>4 | <g' bes'>4 <fis' a'>8 <g' bes'> <d' g'>4 | <g' bes'>4 <fis' a'>8 <g' bes'> <d' g'>4 |
  % Building upwards
  <bes' d''>4-4 <a' c''>8 <bes' d''> <g' bes'>4-2 | <bes' d''>4 <a' c''>8 <bes' d''> <g' bes'>4 | <bes' d''>4 <a' c''>8 <bes' d''> <g' bes'>4 | <bes' d''>4 <a' c''>8 <bes' d''> <g' bes'>4 |
  % High bell climax
  g''4-5 g''8 g'' f''-4 ees''-3 | d''4-5 d''8 d'' c''-4 bes'-3 | c''4-4 c''8 c'' d''-5 c''-4 | g'4-1 g'8 g' g'4 |
  % Rising scale fanfare
  d'8-1 e'-2 fis'-3 g'-1 a'-2 bes'-3 | c''8-4 d''-5 c''4-4 bes'-3 | d'8-1 e'-2 fis'-3 g'-1 a'-2 bes'-3 | c''8-4 d''-5 c''4-4 bes'-3 |
  % High bells over left-hand ostinato
  <d'' g''>2.-5 | <c'' f''>2.-4 | <bes' ees''>2.-3 | <a' d''>2.-2 |
  % Full return
  <g' bes'>4-3 <fis' a'>8 <g' bes'> <d' g'>4-1 | <g' bes'>4 <fis' a'>8 <g' bes'> <d' g'>4 | <g' bes'>4 <fis' a'>8 <g' bes'> <d' g'>4 | <g' bes'>4 <fis' a'>8 <g' bes'> <d' g'>4 |
  % Coda
  bes'4-3 a'8-2 bes'-3 g'4-1 | bes'4 a'8 bes' g'4 | a'4-2 g'8-1 a'-2 fis'4-1 | <d' g' bes'>2.-3 |
  \bar "|."
}

lower = {
  \clef bass
  \key g \minor
  \time 3/4
  <g, d>2.-5 | <g, d>2. | <g, d>2. | <g, d>2. |
  g4-1 <bes d'> r | f4-2 <a d'> r | ees4-3 <g bes> r | d4-4 <fis a> r |
  g,4-5 <g bes> <g bes> | f,4-5 <f a> <f a> | ees,4-5 <ees g> <ees g> | d,4-5 <d fis> <d fis> |
  g,4-5 <g bes d'> <g bes d'> | bes,4-4 <f bes d'> <f bes d'> | c4-3 <g c' ees'> <g c' ees'> | g,4-5 <g bes d'> <g bes d'> |
  <d, d>2.-5 | <g, d g>2. | <d, d>2. | <g, d g>2. |
  bes4-2 a8-3 bes-2 g4-4 | bes4 a8 bes g4 | bes4 a8 bes g4 | bes4 a8 bes g4 |
  <g, g>2.-5 | <f, f>2. | <ees, ees>2. | <d, d>2. |
  <g, d>2.-5 | <g, d>2. | <d, a, d>2. | <g,, d, g,>2. |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 132 }
}
