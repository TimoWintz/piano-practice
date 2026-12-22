\version "2.24.0"

%% Prelude in E minor, op. 28 no. 4 (Frédéric Chopin).
%% Based on the Edition Peters (1879) score typeset by Magnus Lewis-Smith for
%% the Mutopia Project under CC0 1.0.

\header {
  title = "Prelude in E minor, op. 28 no. 4"
  composer = "Frédéric Chopin"
  copyright = "CC0 1.0"
}

upper = \relative c' {
  \clef treble
  \key e \minor
  \time 2/2
  \partial 4

  b8. b'16 |
  b2. c4 |
  b2. c4 |
  b2. c4 |
  b2. bes4 |
  a2. b!4 |
  a2. b4 |
  a2. b8. a16 |
  a2. gis4 ~ |
  gis4 a8 b d8 c e, a |
  fis2. a4 |
  fis2. \acciaccatura b8 a4 |
  g!8 fis c b dis fis \tuplet 3/2 { d' c b } |
  b2. c4 |
  b2. c4 |
  b2. c4 |
  b8. ais16 ais4 gisis'4\turn fis8. e16 |
  e8 dis c' dis, dis e g b, |
  d!8 c \tuplet 3/2 { e e, a } fis4. a8 |
  fis2. \acciaccatura b8 a4 |
  fis2. ~ fis8. e16 |
  e2. fis4 |
  e2. fis4 |
  e2 r2 |
  e2 dis |
  e1 |
  \bar "|."
}

lower = \relative c' {
  \clef bass
  \key e \minor
  \time 2/2
  \partial 4

  r4 |
  <g b e>8 <g b e> <g b e> <g b e> <g b e> <g b e> <g b e> <g b e> |
  <fis a e'>8 <fis a e'> <fis a e'> <fis a e'> <fis a dis> <fis a dis> <fis a dis> <fis a dis> |
  <f a dis>8 <f a dis> <f a dis> <f a dis> <f a d> <f a d> <f gis d'> <f gis d'> |
  <e gis d'>8 <e gis d'> <e gis d'> <e gis d'> <e g d'> <e g d'> <e g cis> <e g cis> |
  <e g c>8 <e g c> <e g c> <e g c> <e fis c'> <e fis c'> <e fis c'> <e fis c'> |
  <e fis c'>8 <e fis c'> <e fis c'> <e fis c'> <dis fis c'> <dis fis c'> <dis fis c'> <dis fis c'> |
  <d fis c'>8 <d fis c'> <d fis c'> <d fis c'> <d fis c'> <d fis c'> <d fis c'> <d fis c'> |
  <d f c'>8 <d f c'> <d f c'> <d f c'> <d f b> <d f b> <d f b> <d f b> |
  <c e b'>8 <c e b'> <c e a> <c e a> <c e a> <c e a> <c e a> <c e a> |
  <b e a>8 <b e a> <b dis a'> <b dis a'> <c e a> <c e a> <c e a> <c e a> |
  <b dis a'>8 <b dis a'> <b dis a'> <b dis a'> <c e a> <c e a> <c e a> <c e a> |
  <b dis a'>4 r r2 |
  <g' b e>8 <g b e> <g b e> <g b e> <g b e> <g b e> <g b e> <g b e> |
  <fis a e'>8 <fis a e'> <fis a e'> <fis a e'> <f a dis> <f a dis> <f a dis> <f a dis> |
  <f gis dis'>8 <f gis dis'> <f gis d'> <f gis d'> <e gis d'> <e gis d'> <e gis d'> <e gis d'> |
  <e g d'>8 <e g d'> <e g cis> <e g cis> <cis e ais> <cis e ais> <c e a> <c e a> |
  <b, b'>8 <a'' c fis a> <a c fis a> <a c fis a> <g b dis fis> <g b e> <g b e> <g b e> |
  <a c e>8 <a c e> a, <e' fis c'> <b e b'> <b e b'> <c e a> <c e a> |
  <b e b'>8 <b e b'> <b e b'> <b e b'> <c e a> <c e a> <c e a> <c e a> |
  <b e b'>8 <b e b'> <b e b'> <b e b'> <b dis b'> <b dis b'> <b dis a'> <b dis a'> |
  <c g'>8 <c g'> <c g'> <c g'> <c bes'> <c bes'> <c e a> <c e a> |
  <b e a>8 <b e a> <b e gis> <b e gis> <b e g> <b e g> <b e g> <b e g> |
  <bes c g'>2 r |
  \absolute { <b,, b, e fis b>2 <b,, fis, b, dis fis b> | <e,, e, e g b>1 | }
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
  \midi { \tempo 4 = 56 }
}
