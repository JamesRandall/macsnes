; Hello: a bit of everything the picture can do at once.
;
; Three backgrounds, 16 sprites, a sky that's a different colour on every
; line, and water that isn't there: it's the same picture, moved about by HDMA.

        title "HELLO FROM MACSNES"
        include "lib/start.inc"
        include "lib/sound.inc"

Wave = $20
Table = $0600                   ; how far across each line is, for HDMA

Main:   lda #$09                ; mode 1, with background 3 in front
        sta BGMODE
        lda #$60                ; maps: 1 at $6000, 2 at $6400, 3 at $6800
        sta BG1SC
        lda #$64
        sta BG2SC
        lda #$68
        sta BG3SC
        lda #$11                ; 1 and 2's characters at $1000, 3's at 0
        sta BG12NBA
        stz BG34NBA
        lda #$02                ; sprites 8 and 16, from $4000
        sta OBSEL

        ldx #0
        stx VMADDL
        ldx #Font
        ldy #FontEnd-Font
        jsr Copy
        ldx #$1000
        stx VMADDL
        ldx #Tiles
        ldy #TilesEnd-Tiles
        jsr Copy
        ldx #$4000
        stx VMADDL
        ldx #Ball
        ldy #64
        jsr Copy
        ldx #$4100
        stx VMADDL
        ldx #Ball+64
        ldy #64
        jsr Copy
        lda #0
        ldx #Palette
        ldy #PaletteEnd-Palette
        jsr Colours
        lda #128
        ldx #BallColours
        ldy #BallEnd-BallColours
        jsr Colours

        ; The hills: 2, a long way off; and 1, nearer.
        ldx #$6400+16*32
        stx VMADDL
        ldx #0
.far:   txa
        and #7
        rep #$20
        and #7
        ora #$0408
        sta VMDATAL
        sep #$20
        inx
        cpx #32
        bne .far
        ldx #15*32
        rep #$20
        lda #$0401
.fill2: sta VMDATAL
        dex
        bne .fill2
        ldx #$6000+20*32
        stx VMADDL
        ldx #0
.near:  txa
        and #7
        ora #$0410
        sta VMDATAL
        inx
        cpx #32
        bne .near
        ldx #11*32
        lda #$0402
.fill1: sta VMDATAL
        dex
        bne .fill1
        sep #$20

        ; Words
        lda #$20
        sta Style
        ldx #$6800+6*32+7
        stx VMADDL
        ldx #Title
        jsr Print
        lda #$24
        sta Style
        ldx #$6800+9*32+5
        stx VMADDL
        ldx #Words
        jsr Print
        ldx #$6800+11*32+4
        stx VMADDL
        ldx #More
        jsr Print

        ; The sky, a line at a time; and the water.
        ldx #$3200              ; one byte, to $2132 (the fixed colour)
        stx DMAP1
        ldx #SkyRed
        stx A1T1L
        stz A1B1
        stx DAS1L
        ldx #$3200
        stx DMAP2
        ldx #SkyGreen
        stx A1T2L
        stz A1B2
        ldx #$3200
        stx DMAP3
        ldx #SkyBlue
        stx A1T3L
        stz A1B3
        ldx #$0D02              ; two bytes, to $210D (how far across 1 is)
        stx DMAP4
        ldx #Table
        stx A1T4L
        stz A1B4
        stz CGWSEL              ; the fixed colour, added to what's behind everything
        lda #$20
        sta CGADSUB
        lda #$17
        sta TM
        jsr Water
        jsr Begin
        lda #$1E
        sta HDMAEN

.loop:  jsr Balls
        jsr Water
        jsr Wait
        bra .loop

Blank:  rep #$20
        lda Frame
        lsr a
        lsr a
        lsr a
        sep #$20
        sta BG2HOFS
        stz BG2HOFS
        lda Frame               ; the title goes up and down
        and #$7F
        rep #$20
        and #$7F
        tax
        sep #$20
        lda Bounce,x            ; (Up is down: it's the background that moves.)
        sta BG3VOFS
        stz BG3VOFS
        rts

; Makes the table for background 1: still to the water's edge, and then each line on its own.
Water:  ldx #0
        lda #100
        sta Table
        lda #92
        sta Table+3
        rep #$20
        lda Frame
        and #$FF
        sta Table+1
        sta Table+4
        sta Wave
        ldx #6
        ldy #32
.line:  sep #$20
        lda #1
        sta Table,x
        rep #$20
        phy
        tya
        asl a
        asl a
        asl a
        clc
        adc Wave
        adc Wave
        and #$FF
        tay
        lda Swell,y
        and #$FF
        clc
        adc Wave
        sta Table+1,x
        ply
        inx
        inx
        inx
        dey
        bne .line
        sep #$20
        stz Table,x
        rts

; Sixteen of them, round and round: all could be on one line, and 34 tiles is
; the most there can be.
Balls:  ldx #0
        ldy #0
.each:  tya                     ; which one, sixteen apart, and how long it's been
        asl a
        asl a
        asl a
        asl a
        clc
        adc Frame
        phx
        rep #$20
        and #$FF
        tax
        sep #$20
        lda Round,x
        plx
        sta Sprites,x
        phx
        txa
        lsr a
        clc
        adc Frame
        adc Frame
        rep #$20
        and #$FF
        tax
        sep #$20
        lda Tall,x
        plx
        sta Sprites+1,x
        stz Sprites+2,x
        tya
        and #3
        asl a
        ora #$20
        sta Sprites+3,x
        inx
        inx
        inx
        inx
        iny
        cpy #16
        bne .each
        ldx #5
        lda #$AA                ; all large
.large: sta Sprites+512,x
        dex
        bpl .large
        rts

Title:  db "HELLO FROM MACSNES!",0
Words:  db "THREE BACKGROUNDS, HDMA",0
More:   db "SPRITES AND A LITTLE TUNE",0

Round:  sine 256, 104, 120
Tall:   sine 256, 40, 72
Swell:  sine 256, 6, 6
Bounce: sine 128, 4, 4

SkyRed:   db 9,$22, 9,$24, 9,$26, 9,$28, 9,$2A, 9,$2C, 9,$2E, 9,$30, 9,$32, 9,$34, 9,$36, 9,$38, 9,$3A, 9,$3C, 9,$3E, 9,$3F, 1,$20, 0
SkyGreen: db 12,$41, 12,$42, 12,$43, 12,$45, 12,$47, 12,$49, 12,$4B, 12,$4D, 12,$4F, 12,$52, 12,$55, 12,$58, 1,$40, 0
SkyBlue:  db 18,$8C, 18,$8E, 18,$90, 18,$91, 18,$92, 18,$92, 18,$91, 18,$8F, 1,$80, 0

Palette:
        rgb 0, $FFFFFF, $402050, 0, 0, $FFE080, $402050, 0
        rgb 0,0,0,0,0,0,0,0
        rgb 0, $186048, $30A060, 0, $405898, $6888C8, 0,0, 0,0,0,0,0,0,0,0
PaletteEnd:

BallColours:
        rgb 0, $FFFFFF, $FF9090, $F04050, $B02040, $701030, 0,0,0,0,0,0,0,0,0,0
        rgb 0, $FFFFFF, $FFF090, $F0C030, $B08020, $704010, 0,0,0,0,0,0,0,0,0,0
        rgb 0, $FFFFFF, $A0FFB0, $40D060, $209050, $105040, 0,0,0,0,0,0,0,0,0,0
        rgb 0, $FFFFFF, $A0D0FF, $4090F0, $2860B0, $183870, 0,0,0,0,0,0,0,0,0,0
BallEnd:

        include "lib/font.inc"

        include "lib/hello.inc"
