\version "2.24.0"

%% Béla Bartók, For Children (Gyermekeknek), Book 1 no. V, on the
%% folk song "Cickom, cickom".
%% Transcribed for piano-practice from the first edition: Rozsnyai Károly,
%% Budapest, 1909 (plates R.K. 376-378), which is in the public domain. The
%% later revised edition (1945) is not used. This transcription is dedicated
%% to the public domain under CC0 1.0

\header {
  title = "Cickom, cickom"
  subtitle = "For Children, book 1 no. 5"
  composer = "Béla Bartók"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key c \major
  \time 2/4
  \tempo "Poco Allegretto"
  c''4-5(\mf_\markup { \italic dolce } g'-2) | c''( g') | g'8-3( f' e'-2 d' | e'4-3 c') |
  c''( g') | c''( g') | g'8( f' e' d' | e'4 c') |
  e'4-3--\mf e'8-2( f') | g'2 |
  e'4-1--\p e'8-2( f') | g'2 |
  g'8-4(\mf a' g' f' | e'4 d') | g'8(\p a' g' f' | e'4_\markup { \italic "poco rit." } d') |
  <c'-2 e'-4>4( <b-1 d'-3> | c'2-2) \bar "||"
  \tempo "Poco più vivo"
  <e'-1 g'-2>8\f <e' g'> <e' g'> <e' g'> | <e' g'> <e' g'> <e' g'> <e' g'> |
  <e'-1 c''-5>4-- <e'-1 g'-2>-- | <e' g'>4-- e'-- |
  <c'-2 e'-4>8\f <c' e'> <c' e'> <c' e'> | <c' e'> <c' e'> <c' e'> <c' e'> |
  <d'-3 f'-5>4-- <c' e'>-- | <bes d'>4-- c'-- |
  \repeat volta 2 {
    g'8-1\p g'-2 g'-1 g'-2 | g'-1 g'-2 a'4-3-- | f'8-1 f'-2 f'-1 f'-3 |
    <c'-1 e'-2>8 <c' e'> <e'-2 g'-4>4-- | <c'-2 e'-4>8 <c' e'> <b-1 d'-3>4-- | c'4-2-- r |
  }
  \tempo "Tempo I"
  c''4(\p_\markup { \italic dolce } g') | c''( g') | g'8( f' e' d' | e'4 c') |
  c''( g') | c''( g') | g'8( f' e' d' | e'4 c') |
  \tempo "Poco più quieto"
  e'4\p e'8( f') | g'2 | e'4\pp e'8( f') | g'2 |
  g'8(\p a' g' f' | e'4 d') | g'8(\pp a' g' f' | e'4 d') |
  <c' e'>2_\markup { \italic rit. } | <b d'>2 | c'2~ | c'2 |
  \bar "|."
}

lower = {
  \clef bass
  \key c \major
  \time 2/4
  r4 <c-5 e-3 g-1>-. | r <c e g>-. | r <c f g>-. | r <c e g>-. |
  r4 <c e g>-. | r <c e g>-. | r <c f g>-. | r <c e g>-. |
  r4 <a-3 c'-1>( | <g-4 b-2>2) |
  r4 <a-3 c'-1>( | <e-5 b-2>2) | R2 | <f-4 a-2 c'-1>2 | R2 | <d-5 a-2 c'-1>2 |
  g4-1( g,-5 | <c-3 e-2 g-1>2) \bar "||"
  R2 | R2 | c4-5--\f e-4-- | g4-2-- c'-1-- |
  R2 | bes2-1~\f | bes4 d-5-- | e4-4-- <f-3 a-1>-- |
  \repeat volta 2 {
    r4 <d-4 f-2 bes-1>-. | <cis-5 e-3 a-1>8-. <cis e a>-. <cis e a>4-- | r4 <d-4 f-2 a-1>-. |
    e4.-3( f8 | g8) g g,4-- | <c-3 e-2 g-1>4-- r |
  }
  r4 <c e g>-. | r <c e g>-. | r <c f g>-. | r <c e g> |
  r4 <c e g> | r <c e g> | r <c f g> | r <c e g> |
  r4 <a c'>( | <g b>2) | r4 <a c'>( | <e b>2) |
  R2 | <f a c'>2 | R2 | <d a c'>2 |
  g2-1 | <g,-5 d-4>2 | <c-3 e-2 g-1>2~ | <c e g>2 |
  \bar "|."
}

\score {
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \layout { }
}

\score {
  \unfoldRepeats
  \new PianoStaff <<
    \new Staff = "upper" \upper
    \new Staff = "lower" \lower
  >>
  \midi { \tempo 4 = 90 }
}
