\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. VI, on the
%% folk song "Hej tulipán, tulipán".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0

\header {
  title = "Hej tulipán, tulipán"
  subtitle = "For Children, book 1 no. 6"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Allegro"
  R2 | R2 | R2 | R2 |
  a'8-2-.\f_\markup { \italic "molto marcato" } a'-1-. a'-2-. a'-1-. | g'-2( a'-3) f'4-1-- |
  a'8-. a'-. a'-. a'-. | g'( a') f'4-- |
  g'8-2( f'-1) f'-2( e'-1) | e'-2( f'-3) d'4-1-- |
  g'8( f') f'( e') | e'( f') d'4~\sf | d'2~ | d'2~ | d'2~ | d'2 |
  a'8-.\mf a'-. a'-. a'-. | g'( a') f'4-- | a'8-. a'-. a'-. a'-. | g'( a') f'4-- |
  g'8( f') f'( e') | e'( f') d'4-- |
  g'8( f') f'( e') | e'( f') d'4~\sf | d'2~ | d'2~ | d'2~ | d'2 |
  a'8-.\p a'-. a'-. a'-. | g'( a') f'4-- | a'8-. a'-. a'-. a'-. | g'( a') f'4-- |
  g'8( f') f'( e') | e'( f') d'4-- |
  g'8( f') f'( e') | e'( f') d'4-^~ | d'2~ | d'2~ | d'2~ | d'2 |
  a'8-.\pp a'-. a'-. a'-. | g'( a') f'4-- | a'8-. a'-. a'-. a'-. | g'( a') f'4-- |
  g'8( f') f'( e') | e'( f') d'4-- |
  g'8( f') f'( e') | e'( f') d'4->~ | d'2 |
  R2 | e'8(\ppp f') d'4~ | d'2~ | d'2 |
  e'8( f') d'4~ | d'2~ | d'2~ | d'2 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 2/4
  <d-5 a-1>8-.\f <d a>-. <d a>-. <d a>-. | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  <d a>8 <d a> <d a> <d a> | <d-4 bes-1>8 <d bes> <d bes> <d bes> |
  <d bes>8 <d bes> <d bes> <d bes> |
  <c-5 a-1>8 <c a> <c a> <c a> | <c a>8 <c a> <c a> <c a> |
  <b,-5 g-1>8 <b, g> <b, g> <b, g> | <b, g>8 <b, g> <b, g> <b, g> |
  <b, g>8 <b, g> <b, g> <b, g> | <b, g>8 <b, g> <b, g> <b, g> |
  <b, g>8 <b, g> <b, g> <b, g> |
  R2 | <g-3 b-1>8 <g b> <g b> <g b> | R2 | <g b>8 <g b> <g b> <g b> |
  R2 | <g b>8 <g b> <g b> <g b> | R2 |
  <f-4 bes-2>8 <f bes> <f bes> <f bes> | <f bes>8 <f bes> <f bes> <f bes> |
  <f bes>8 <f bes> <f bes> <f bes> | <f bes>8 <f bes> <f bes> <f bes> |
  <f bes>8 <f bes> <f bes> <f bes> |
  R2 | <f-4 c'-1>8 <f c'> <f c'> <f c'> |
  <f c'>8 <f c'> <f c'> <f c'> | <f c'>8 <f c'> <f c'> <f c'> |
  <f c'>8 <f c'> <f c'> <f c'> |
  <d-5 b-1>8 <d b> <d b> <d b> | <d b>8 <d b> <d b> <d b> |
  <d-5 bes-2>8 <d bes> <d bes> <d bes> | <d bes>8 <d bes> <d bes> <d bes> |
  <d bes>8 <d bes> <d bes> <d bes> |
  R2 | <d-5 a-1>8 <d a> <d a> <d a> | <d a>8 <d a> <d a> <d a> |
  R2 | <d a>8 <d a> <d a> <d a> | R2 | <d a>8 <d a> <d a> <d a> |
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
