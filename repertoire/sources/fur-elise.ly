\version "2.24.0"

%% Für Elise, WoO 59 — Ludwig van Beethoven.
%% Adapted from the Mutopia Project edition by Stelios Samelis (Mutopia-2015/08/18-931),
%% based on Breitkopf & Härtel (1888), placed in the public domain under CC0 1.0
%% (https://creativecommons.org/publicdomain/zero/1.0/).
%% Reformatted with clean pickup/repeat barlines and explicit triplet groups for piano-practice.

\header {
  title = "Für Elise, WoO 59"
  composer = "Ludwig van Beethoven"
  copyright = "CC0 1.0"
}

upper = {
  \clef treble
  \key a \minor
  \time 3/8
  \partial 8
  e''16 dis'' |
  \repeat volta 2 {
    e''16 dis'' e'' b' d'' c'' | a'8 r16 c' e' a' | b'8 r16 e' gis' b' |
    c''8 r16 e' e'' dis'' | e''16 dis'' e'' b' d'' c'' | a'8 r16 c' e' a' | b'8 r16 e' c'' b' |
  }
  \alternative {
    { a'4 e''16 dis'' | }
    { a'8 r16 b' c'' d'' | }
  }
  \repeat volta 2 {
    e''8. g'16 f'' e'' | d''8. f'16 e'' d'' | c''8. e'16 d'' c'' | b'8 r16 e' e'' r |
    r16 e'' e''' r r dis'' | e''8 r16 dis'' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
    a'8 r16 c' e' a' | b'8 r16 e' gis' b' | c''8 r16 e' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
    a'8 r16 c' e' a' | b'8 r16 e' c'' b' |
  }
  \alternative {
    { a'8 r16 b' c'' d'' | }
    { a'8 r16 <e' c''> <f' c''> <e' g' c''> | }
  }

  \grace { f'16[ a'] } c''4 f''16. e''32 | e''8 d'' bes''16. a''32 | a''16 g'' f'' e'' d'' c'' |
  bes'8 a' \appoggiatura bes'32 a'32 g' a' bes' | c''4 d''16 dis'' | e''8. e''16 f'' a' | c''4 d''16. b'32 |
  c''32 g'' g' g'' a' g'' b' g'' c'' g'' d'' g'' | e''32 g'' c''' b'' a'' g'' f'' e'' d'' g'' f'' d'' |
  c''32 g'' g' g'' a' g'' b' g'' c'' g'' d'' g'' | e''32 g'' c''' b'' a'' g'' f'' e'' d'' g'' f'' d'' |
  e''32 f'' e'' dis'' e'' b' e'' dis'' e'' b' e'' dis'' | e''8. b'16 e'' dis'' |
  e''8. b'16 e'' dis'' | e''16 dis'' e'' dis'' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
  a'8 r16 c' e' a' | b'8 r16 e' gis' b' | c''8 r16 e' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
  a'8 r16 c' e' a' | b'8 r16 e' c'' b' |
  a'8 r16 b' c'' d'' | e''8. g'16 f'' e'' | d''8. f'16 e'' d'' | c''8. e'16 d'' c'' | b'8 r16 e' e'' r |
  r16 e'' e''' r r dis'' | e''8 r16 dis'' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
  a'8 r16 c' e' a' | b'8 r16 e' gis' b' | c''8 r16 e' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
  a'8 r16 c' e' a' | b'8 r16 e' c'' b' |

  a'8 r r | <e' g' bes' cis''>4. | <f' a' d''>4 <cis'' e''>16 <d'' f''> | <gis' d'' f''>4 <gis' d'' f''>8 | <a' c'' e''>4. |
  <f' d''>4 <e' c''>16 <d' b'> | <c' fis' a'>4 <c' a'>8 | <c' a'>8 <e' c''> <d' b'> | <c' a'>4. |
  <e' g' bes' cis''>4. | <f' a' d''>4 <cis'' e''>16 <d'' f''> | <d'' f''>4 <d'' f''>8 | <d'' f''>4. |
  <g' ees''>4 <f' d''>16 <ees' c''> | <d' f' bes'>4 <d' f' a'>8 | <d' f' gis'>4 <d' f' gis'>8 | <c' e' a'>4 r8 | <e' b'>8 r r |
  \tuplet 3/2 { a16 c' e' } \tuplet 3/2 { a'16 c'' e'' } \tuplet 3/2 { d''16 c'' b' } |
  \tuplet 3/2 { a'16 c'' e'' } \tuplet 3/2 { a''16 c''' e''' } \tuplet 3/2 { d'''16 c''' b'' } |
  \tuplet 3/2 { a''16 c''' e''' } \tuplet 3/2 { a'''16 c'''' e'''' } \tuplet 3/2 { d''''16 c'''' b''' } |
  \tuplet 3/2 { bes'''16 a''' gis''' } \tuplet 3/2 { g'''16 fis''' f''' } \tuplet 3/2 { e'''16 dis''' d''' } |
  \tuplet 3/2 { cis'''16 c''' b'' } \tuplet 3/2 { bes''16 a'' gis'' } \tuplet 3/2 { g''16 fis'' f'' } |

  e''16 dis'' e'' b' d'' c'' | a'8 r16 c' e' a' | b'8 r16 e' gis' b' |
  c''8 r16 e' e'' dis'' | e''16 dis'' e'' b' d'' c'' | a'8 r16 c' e' a' | b'8 r16 e' c'' b' |
  a'8 r16 b' c'' d'' | e''8. g'16 f'' e'' | d''8. f'16 e'' d'' | c''8. e'16 d'' c'' | b'8 r16 e' e'' r |
  r16 e'' e''' r r dis'' | e''8 r16 dis'' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
  a'8 r16 c' e' a' | b'8 r16 e' gis' b' | c''8 r16 e' e'' dis'' | e''16 dis'' e'' b' d'' c'' |
  a'8 r16 c' e' a' | b'8 r16 e' c'' b' |
  a'4
  \bar "|."
}

lower = {
  \clef bass
  \key a \minor
  \time 3/8
  \partial 8
  r8 |
  \repeat volta 2 {
    R4. | a,16 e a r r8 | e,16 e gis r r8 |
    a,16 e a r r8 | R4. | a,16 e a r r8 | e,16 e gis r r8 |
  }
  \alternative {
    { a,16 e a r r8 | }
    { a,16 e a r r8 | }
  }
  \repeat volta 2 {
    c16 g c' r r8 | g,16 g b r r8 | a,16 e a r r8 | e,16 e e' r r16 \clef treble e'16 |
    e''16 r r dis'' e'' r | r16 dis'' e'' r r8 | R4. |
    \clef bass a,16 e a r r8 | e,16 e gis r r8 | a,16 e a r r8 | R4. |
    a,16 e a r r8 | e,16 e gis r r8 |
  }
  \alternative {
    { a,16 e a r r8 | }
    { a,16 e a <bes c'> <a c'> <g bes c'> | }
  }

  f16 a c' a c' a | f16 bes d' bes d' bes | f16 e' <f g bes> e' <f g bes> e' |
  f16 a c' a c' a | f16 a c' a c' a | e16 a c' a <d d'> f |
  g16 e' g e' g f' | \clef treble <c' e'>8 r16 <f' g'> <e' g'> <d' f' g'> | <c' e' g'>8 \clef bass <f a>8 <g b> |
  \clef treble c'8 r16 <f' g'> <e' g'> <d' f' g'> | <c' e' g'>8 \clef bass <f a>8 <g b> |
  <gis b>8 r r | R4. | R4. | R4. | R4. |
  a,16 e a r r8 | e,16 e gis r r8 | a,16 e a r r8 | R4. |
  a,16 e a r r8 | e,16 e gis r r8 |
  a,16 e a r r8 | c16 g c' r r8 | g,16 g b r r8 | a,16 e a r r8 | e,16 e e' r r16 \clef treble e'16 |
  e''16 r r dis'' e'' r | r16 dis'' e'' r r8 | R4. |
  \clef bass a,16 e a r r8 | e,16 e gis r r8 | a,16 e a r r8 | R4. |
  a,16 e a r r8 | e,16 e gis r r8 |

  a,16 a, a, a, a, a, | a,16 a, a, a, a, a, | a,16 a, a, a, a, a, | a,16 a, a, a, a, a, | a,16 a, a, a, a, a, |
  <d, a,>16 <d, a,> <d, a,> <d, a,> <d, a,> <d, a,> | <dis, a,>16 <dis, a,> <dis, a,> <dis, a,> <dis, a,> <dis, a,> |
  <e, a,>16 <e, a,> <e, a,> <e, a,> <e, gis,> <e, gis,> | <a,, a,>16 a, a, a, a, a, |
  a,16 a, a, a, a, a, | a,16 a, a, a, a, a, | a,16 a, a, a, a, a, |
  bes,16 bes, bes, bes, bes, bes, | bes,16 bes, bes, bes, bes, bes, | bes,16 bes, bes, bes, bes, bes, |
  b,16 b, b, b, b, b, | c4 r8 | <e gis>8 r r |
  a,,8 r <a c' e'> | <a c' e'>8 r <a c' e'> | <a c' e'>8 r <a c' e'> | <a c' e'>8 r r | R4. |

  R4. | a,16 e a r r8 | e,16 e gis r r8 |
  a,16 e a r r8 | R4. | a,16 e a r r8 | e,16 e gis r r8 |
  a,16 e a r r8 | c16 g c' r r8 | g,16 g b r r8 | a,16 e a r r8 | e,16 e e' r r16 \clef treble e'16 |
  e''16 r r dis'' e'' r | r16 dis'' e'' r r8 | R4. |
  \clef bass a,16 e a r r8 | e,16 e gis r r8 | a,16 e a r r8 | R4. |
  a,16 e a r r8 | e,16 e gis r r8 |
  <a,, a,>4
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
  \midi { \tempo 4 = 72 }
}
