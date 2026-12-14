#[cfg(test)]
mod tests {
    use ::nmea::ParseResult;
    use ::nmea::parse_str;
    use ::nmea::sentences::gsa::GsaMode2;

    #[test]
    fn u_blox_examples_parse() {
        let ParseResult::GSA(gsa) = parse_str("$GPGSA,A,3,23,29,07,08,09,18,26,28,,,,,1.94,1.18,1.54,1*10").unwrap()
        else {
            panic!("GSA")
        };
        assert_eq!(gsa.mode2, GsaMode2::Fix3D);
        assert_eq!(gsa.fix_sats_prn.len(), 8);
        let ParseResult::GSV(gsv) = parse_str("$GPGSV,3,1,09,09,,,17,10,,,40,12,,,49,13,,,35,1*6F").unwrap() else {
            panic!("GSV")
        };
        assert_eq!(gsv.sats_in_view, 9);
        let ParseResult::GSV(gsv) = parse_str("$GPGSV,1,1,03,12,,,42,24,,,47,32,,,37,5*66").unwrap() else {
            panic!("GSV signal 5")
        };
        assert_eq!(gsv.sats_in_view, 3);
        let ParseResult::GSV(gsv) = parse_str("$GAGSV,1,1,00,2*76").unwrap() else {
            panic!("empty GSV")
        };
        assert_eq!(gsv.sats_in_view, 0);
        let ParseResult::GST(gst) = parse_str("$GPGST,082356.00,1.8,,,,1.7,1.3,2.2*7E").unwrap() else {
            panic!("GST")
        };
        assert_eq!((gst.lat_sd, gst.long_sd), (Some(1.7), Some(1.3)));
        let ParseResult::RMC(rmc) =
            parse_str("$GPRMC,083559.00,A,4717.11437,N,00833.91522,E,0.004,77.52,091202,,,A,V*2D").unwrap()
        else {
            panic!("RMC")
        };
        assert!((rmc.lat.unwrap() - 47.285_239_5).abs() < 1e-6);
        assert_eq!(rmc.true_course, Some(77.52));
        let ParseResult::RMC(rmc) =
            parse_str("$GNRMC,014230.00,A,4722.80340,N,00831.68218,E,0.000,,120477,,,A,V*14").unwrap()
        else {
            panic!("RMC no course")
        };
        assert_eq!(rmc.true_course, None);
        let ParseResult::GGA(gga) =
            parse_str("$GPGGA,092725.00,4717.11399,N,00833.91590,E,1,08,1.01,499.6,M,48.0,M,,*5B").unwrap()
        else {
            panic!("GGA")
        };
        assert_eq!((gga.fix_satellites, gga.altitude), (Some(8), Some(499.6)));
    }
}
