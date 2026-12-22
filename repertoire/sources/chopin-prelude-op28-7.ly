\version "2.24.0"

%% Prelude in A major, op. 28 no. 7 (Frédéric Chopin).
%% Based on the Edition Peters score typeset by Magnus Lewis-Smith for the
%% Mutopia Project under CC0 1.0.

\header {
  title = "Prelude in A major, op. 28 no. 7"
  composer = "Frédéric Chopin"
  copyright = "CC0 1.0"
}

upper = \relative e' {
  \clef treble
  \key a \major
  \time 3/4
  \partial 4

  e4 |
  cis'8. d16 <d, gis b>4 <d gis b> |
  <d gis b>2 <d fis>4 |
  <bis dis>8. <cis e>16 <cis a'>4 <cis a'> |
  <cis a'>2
  <<
    { <e, cis'>4 | s4 <fis d'>4 <fis d'> | <fis d'>2 } \\
    { s4 | <cis ais'>8. <d b'>16 ~ d2 ~ | d2 }
  >>
  <d gis>4 |
  <d gis>8. <cis a'>16 <cis cis'>4 <cis cis'> |
  <cis cis'>2
  <<
    { s4 | cis'8. d16 s4 s | s2 } \\
    { e,4 ~ | <e gis>4 <d gis b>4 <d gis b> | <d gis b>2 }
  >>
  <<
    { <d' fis>4 | s4 <a' cis> <a cis> | <ais, cis e ais cis>2 } \\
    { s4 | <bis dis>8. <cis e>16 ~ <cis e>2 | s2 }
  >>
  <ais, cis>4 |
  <ais cis>8. <b d>16 <b fis'>4 <a fis'> |
  <gis fis'>2 <d gis>4 |
  <<
    { <d b'>8. <cis a'>16 <cis' a'>4 <cis a'> | <cis a'>2 r4 } \\
    { s4 \acciaccatura a8 a2 ~ | a2 s4 }
  >>
  \bar "|."
}

lower = \relative e, {
  \clef bass
  \key a \major
  \time 3/4
  \partial 4

  r4 |
  e4 <e' e'> <e e'> |
  <e e'>2 r4 |
  a,4 <a' e'> <a e'> |
  <a e'>2 r4 |
  e,4 <e' b'> <e b'> |
  <e b'>2 r4 |
  a,,4 <e'' a e'> <e a e'> |
  <e a e'>2 r4 |
  e,4 <e' e'> <e e'> |
  <e e'>2 r4 |
  a,4 <a' a'> <a a'> |
  <fis cis' e fis>2 r4 |
  b,,4 <fis'' d'> <fis b d> |
  <e b' d>2 r4 |
  a,,4 <e'' a e'> <a e'> |
  <a e'>2 r4 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 80 }
}
