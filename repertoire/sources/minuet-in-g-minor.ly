\version "2.24.0"

%% Minuet in G minor, BWV Anh. 115 (Notebook for Anna Magdalena Bach).
%% Attributed to Christian Petzold.
%% Based on the Bach-Gesellschaft edition typeset by Allen Garvin for the
%% Mutopia Project under CC0 1.0.

\header {
  title = "Minuet in G minor, BWV Anh. 115"
  composer = "Christian Petzold (attr. J. S. Bach)"
  copyright = "CC0 1.0"
}

upper = \relative c''' {
  \clef treble
  \key g \minor
  \time 3/4

  \repeat volta 2 {
    bes4 a g |
    a4 d, d |
    g4 g,8[ a bes c] |
    d2. |
    ees4 f8[ ees d c] |
    d4 ees8[ d c bes] |
    c4 d8[ c bes c] |
    a2.\prall |
    bes'4 a\prall g |
    a4 d, d |
    g4 g,8[ a bes c] |
    d2. |
    f4\mordent g8[ f ees d] |
    ees4 f8[ ees d c] |
    d4 g c,\prall |
    <d, f bes>2. |
  }
  \repeat volta 2 {
    d'4 bes8[ c d e!] |
    f4 g a |
    bes4 g8[ a bes g] |
    a4 g8[ a] f4 |
    f,8[ g a bes c d] |
    ees4 d\mordent c |
    f4 bes, a |
    bes2. |
    g4 d'8[ c] d4 |
    g,4 ees'8[ d] ees4 |
    g,8[ d' fis, c' g bes] |
    a2 r4 |
    d,8[ e fis g a bes] |
    c4 bes a |
    bes8[\prall c16 d] g,4 fis |
    <bes, d g>2. |
  }
  \bar "|."
}

lower = \relative c' {
  \clef bass
  \key g \minor
  \time 3/4

  \repeat volta 2 {
    g2. |
    f2. |
    ees2. |
    d4 d'8[ c bes a] |
    <g bes>2 a4 |
    bes2 g4 |
    a4 fis g |
    d4 d'8[ c bes a] |
    g2. |
    f2. |
    ees2. |
    d4 d'8[ c b a] |
    <d b>2 g,4 |
    c4 a f |
    bes4 ees, <f a> |
    bes4 bes,2 |
  }
  \repeat volta 2 {
    bes'2. |
    a4 g f |
    g4 e c |
    f2 r4 |
    a4 g f |
    g4 f ees |
    d4 ees f |
    bes,4 d' c |
    <d b>2. |
    c2. |
    bes4 a g |
    d'4 a8[ g fis e] |
    d2 r4 |
    ees4 d c |
    bes4 c d |
    g4 g,2 |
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
  \midi { \tempo 4 = 104 }
}
