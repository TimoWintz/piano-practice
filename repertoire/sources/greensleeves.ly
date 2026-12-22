\version "2.24.0"

%% Expressive 6/8 arrangement in E minor with flowing broken-chord left hand and Dorian/melodic-minor inflections.
%% An arrangement for piano-practice, level 3. The melody is in the
%% public domain; this arrangement is dedicated to the public domain under
%% CC0 1.0 (https://creativecommons.org/publicdomain/zero/1.0/).

\header {
  title = "Greensleeves (What Child Is This)"
  composer = "Traditional (English)"
  arranger = "piano-practice"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key e \minor
  \time 6/8
  \partial 8
  e'8-1 |
  g'4-2 a'8-3 b'8.-4 c''16-5 b'8-4 | a'4-3 fis'8-2 d'8.-1 e'16-2 fis'8-3 | g'4-4 e'8-2 e'8. dis'16-1 e'8-2 | fis'4-3 dis'8-2 b4-1 e'8-2 |
  g'4-2 a'8-3 b'8.-4 c''16-5 b'8-4 | a'4-3 fis'8-2 d'8.-1 e'16-2 fis'8-3 | g'8.-4 fis'16-3 e'8-2 dis'8.-3 cis'16-2 dis'8-3 | e'4.-4 e'4 r8 |
  <g' d''>4.-5 <g' d''>8. c''16-4 <g' b'>8-3 | <fis' a'>4-3 fis'8-2 d'8.-1 e'16-2 fis'8-3 | <e' g'>4-4 e'8-2 e'8. dis'16-1 e'8-2 | <dis' fis'>4-3 dis'8-2 b4.-1 |
  <g' d''>4.-5 <g' d''>8. c''16-4 <g' b'>8-3 | <fis' a'>4-3 fis'8-2 d'8.-1 e'16-2 fis'8-3 | g'8.-4 fis'16-3 e'8-2 dis'8.-3 cis'16-2 dis'8-3 | <b e'>4.-4 <b e'>4. |
  \bar "|."
}

lower = {
  \clef bass
  \key e \minor
  \time 6/8
  \partial 8
  r8 |
  e,8-5 b, e g b, e | d,8-5 a, d fis a, d | c,8-5 g, c e g, c | b,,8-5 fis, a, dis a, fis, |
  e,8-5 b, e g b, e | d,8-5 a, d fis a, d | c,8-5 g, c b,, fis, a, | e,8-5 b, e g b, e |
  g,8-5 d g b d g | d,8-5 a, d fis a, d | c,8-5 g, c e g, c | b,,8-5 fis, a, dis a, fis, |
  g,8-5 d g b d g | d,8-5 a, d fis a, d | c,8-5 g, c b,, fis, a, | e,8-5 b, e <e, g, b,>4. |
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
