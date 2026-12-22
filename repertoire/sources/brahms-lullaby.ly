\version "2.24.0"

%% Lullaby (Wiegenlied), op. 49 no. 4 (Johannes Brahms).
%% A level 2 piano arrangement for piano-practice: tender melody in F major
%% with a rocking left-hand accompaniment. Melody in the public domain;
%% arrangement dedicated to the public domain under CC0 1.0.

\header {
  title = "Lullaby (Wiegenlied), op. 49 no. 4"
  composer = "Johannes Brahms"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key f \major
  \time 3/4
  \partial 4

  a'8-2 a' |
  c''4.-4 a'8-2 a'4 |
  c''2-4 a'8-1 c''-2 |
  f''4-5 e''4.-4 d''8-3 |
  d''4-3 c''-2 g'8-1 a'-2 |
  bes'4-3 g'-1 g'8 a' |
  bes'2-3 g'8-1 bes'-2 |
  e''8-5 d''-4 c''4-3 e''-5 |
  f''2-5 f'8-1 f' |
  f''2-5 d''8-3 bes'-2 |
  c''2-4 a'8-2 f'-1 |
  bes'4-3 c''-4 d''-5 |
  c''2-4 f'8-1 f' |
  f''2-5 d''8-3 bes'-2 |
  c''2-4 a'8-2 f'-1 |
  bes'4-4 a'-3 g'-2 |
  f'2.-1 |
  \bar "|."
}

lower = {
  \clef bass
  \key f \major
  \time 3/4
  \partial 4

  r4 |
  f,4-5 c-2 a-1 |
  f,4 c a |
  f,4 c bes-1 |
  f,4 c a-1 |
  c,4-5 c-2 bes-1 |
  c,4 c bes |
  c,4 c bes |
  f,4-5 c-2 a-1 |
  bes,,4-5 f-2 bes-1 |
  f,4-5 c-2 a-1 |
  g,4-5 d-2 bes-1 |
  f,4-5 c-2 a-1 |
  bes,,4-5 f-2 bes-1 |
  f,4-5 c-2 a-1 |
  c,4-5 c-2 bes-1 |
  f,4-5 <c-2 f-1>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 72 }
}
