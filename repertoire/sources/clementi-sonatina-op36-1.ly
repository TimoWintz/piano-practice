\version "2.24.0"

%% Sonatina in C major, op. 36 no. 1, 1st movement (Spiritoso).
%% Based on the G. Schirmer (1893) edition typeset by Brian D. Rude for the
%% Mutopia Project under CC0 1.0.

\header {
  title = "Sonatina in C major, op. 36 no. 1 (1st mvt)"
  composer = "Muzio Clementi"
  copyright = "CC0 1.0"
}

upper = \relative c'' {
  \clef treble
  \key c \major
  \time 2/2

  \repeat volta 2 {
    c4 e8 c g4 g |
    c4 e8 c g4 g' |
    f8 e d c b c b c |
    d8 c b a g4 r |
    c4 e8 c g4 g |
    e'4 g8 e c4 e8 c |
    d8 b c a b g a fis |
    g8 a b c d e fis g |
    a,4 a' a a |
    b,8 c d e fis g a b |
    c,4 c' c c |
    d,8 g b d c b a g |
    fis8 e g fis a g fis e |
    e8 d c b d c b a |
    g2 r |
  }
  \repeat volta 2 {
    b4 d8 b g4 g |
    c4 ees8 c g4 g' |
    f4 d ees c |
    b8 c d b g4 g |
    g'8 g, g' g, g' g, g' g, |
    g'8 g, g' g, g' g, g' g, |
    d'8 ees f d f ees d c |
    <b g'>4 r r2 |
    c,4 e8 c g4 g |
    c4 e8 c g4 g' |
    f8 e d c b c b c |
    d8 c b a g4 r |
    c4 g8 c e4 e |
    e4 c8 e g4 c |
    <e, g>4 <d f> <c e> <b d> |
    c8 d e f g a b c |
    d,4 d' d d |
    e,8 f g a b c d e |
    f,4 f' f f |
    g,8 c e g f e d c |
    a'8 g f e d c b a |
    g8 a f g e f d e |
    c4 r r2 |
  }
  \bar "|."
}

lower = \relative c {
  \clef bass
  \key c \major
  \time 2/2

  \repeat volta 2 {
    c4 r r2 |
    c4 r r2 |
    c4 r c r |
    g4 r g'8 f e d |
    c4 r r2 |
    c'4 r r fis, |
    g4 c, d d, |
    g4 r r2 |
    fis'8 d' a d fis, d' a d |
    g,4 r r2 |
    a8 d c d a d c d |
    b4 r r2 |
    c4 r c, r |
    d4 r d, r |
    g8 b d g g,4 r |
  }
  \repeat volta 2 {
    f''1 |
    ees1 |
    b2 c |
    g2 r |
    f'4 g, d' g, |
    ees'4 g, c g |
    b4 r c r |
    g4 g, g'8 f e d |
    c4 r r2 |
    c4 r r2 |
    c4 r c r |
    g4 r g8 f e d |
    c4 r r2 |
    c'4 r r2 |
    g'4 r g, r |
    c4 r r2 |
    b8 g' d g b, g' d g |
    c,4 r r2 |
    d8 g f g d g f g |
    e4 r r2 |
    f4 r f r |
    g4 r g, r |
    c,8 e g c c,4 r |
  }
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
  \unfoldRepeats {
    \new PianoStaff <<
      \new Staff = "upper" \upper
      \new Staff = "lower" \lower
    >>
  }
  \midi { \tempo 4 = 120 }
}
