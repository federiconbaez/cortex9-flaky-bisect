//! Posterior conjunta sobre (commit culpable, tasa de falla) y elección por ganancia de información.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Fail,
    Pass,
    Skip,
}

/// Grilla de tasas de falla posibles en un commit malo: 0,05, 0,10 … 1,00.
pub fn rate_grid() -> Vec<f64> {
    (1..=20).map(|i| i as f64 / 20.0).collect()
}

fn xlogx(x: f64) -> f64 {
    if x > 0.0 {
        x * x.ln()
    } else {
        0.0
    }
}

#[derive(Clone, Debug)]
pub struct Posterior {
    /// Cantidad de commits, incluido el bueno conocido (índice 0).
    m: usize,
    rates: Vec<f64>,
    /// Probabilidad de que falle un commit bueno.
    q: f64,
    /// w[k * g + j] = P(culpable = k, tasa = rates[j]); fila 0 siempre en cero.
    w: Vec<f64>,
}

impl Posterior {
    /// `fail_rate`: tasa de falla conocida en commits malos; `None` la estima con la grilla.
    pub fn new(m: usize, q: f64, fail_rate: Option<f64>) -> Self {
        assert!(m >= 2, "hacen falta al menos el commit bueno y el malo");
        let rates = fail_rate.map_or_else(rate_grid, |r| vec![r]);
        let g = rates.len();
        let mut w = vec![0.0; m * g];
        let cell = 1.0 / ((m - 1) * g) as f64;
        for x in w.iter_mut().skip(g) {
            *x = cell;
        }
        Posterior { m, rates, q, w }
    }

    pub fn commits(&self) -> usize {
        self.m
    }

    fn g(&self) -> usize {
        self.rates.len()
    }

    /// Actualiza con el resultado de probar el commit `i`.
    pub fn observe(&mut self, i: usize, outcome: Outcome) {
        if outcome == Outcome::Skip {
            return;
        }
        let g = self.g();
        for k in 1..self.m {
            for j in 0..g {
                let pf = if i >= k { self.rates[j] } else { self.q };
                self.w[k * g + j] *= if outcome == Outcome::Fail {
                    pf
                } else {
                    1.0 - pf
                };
            }
        }
        let total: f64 = self.w.iter().sum();
        if total > 0.0 {
            self.w.iter_mut().for_each(|x| *x /= total);
        } else {
            // Evidencia imposible bajo el modelo (por ejemplo, q = 0 y falla el commit bueno): se reinicia.
            let fixed = (self.rates.len() == 1).then(|| self.rates[0]);
            *self = Posterior::new(self.m, self.q, fixed);
        }
    }

    /// P(culpable = k) para k en 0..m (el 0 siempre vale 0).
    pub fn marginal(&self) -> Vec<f64> {
        self.w.chunks(self.g()).map(|r| r.iter().sum()).collect()
    }

    /// Media posterior de la tasa de falla en commits malos.
    pub fn rate_mean(&self) -> f64 {
        let g = self.g();
        (0..self.w.len())
            .map(|x| self.w[x] * self.rates[x % g])
            .sum()
    }

    pub fn best(&self) -> (usize, f64) {
        let m = self.marginal();
        let (k, p) = m
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)))
            .expect("m >= 2");
        (k, *p)
    }

    pub fn entropy(&self) -> f64 {
        -self.marginal().iter().map(|&b| xlogx(b)).sum::<f64>()
    }

    /// Ganancia de información esperada (en nats) de probar cada commit 0..m, en O(m · grilla).
    pub fn gains(&self) -> Vec<f64> {
        let g = self.g();
        let q = self.q;
        let b: Vec<f64> = self.marginal();
        let a: Vec<f64> = (0..self.m)
            .map(|k| (0..g).map(|j| self.w[k * g + j] * self.rates[j]).sum())
            .collect();
        let total_blb: f64 = b.iter().map(|&x| xlogx(x)).sum();
        let h_now = -total_blb;
        let (mut sa, mut sb, mut pa, mut pc, mut pbl) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let mut out = Vec::with_capacity(self.m);
        for i in 0..self.m {
            sa += a[i];
            sb += b[i];
            pa += xlogx(a[i]);
            pc += xlogx((b[i] - a[i]).max(0.0));
            pbl += xlogx(b[i]);
            let rest = (1.0 - sb).max(0.0);
            let tail = total_blb - pbl;
            let p_fail = sa + q * rest;
            let p_pass = (1.0 - p_fail).max(0.0);
            let f_logf = pa
                + if q > 0.0 {
                    q * (q.ln() * rest + tail)
                } else {
                    0.0
                };
            let g_logg = pc
                + if q < 1.0 {
                    (1.0 - q) * ((1.0 - q).ln() * rest + tail)
                } else {
                    0.0
                };
            let expected = xlogx(p_fail) - f_logf + xlogx(p_pass) - g_logg;
            out.push((h_now - expected).max(0.0));
        }
        out
    }

    /// Próximo commit a probar, salteando los no probables. `None` si ninguno aporta información.
    pub fn choose(&self, skipped: &[bool]) -> Option<usize> {
        self.gains()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !skipped.get(*i).copied().unwrap_or(false))
            .filter(|(_, gain)| *gain > 1e-12)
            .max_by(|x, y| x.1.total_cmp(&y.1).then(y.0.cmp(&x.0)))
            .map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brute_gain(p: &Posterior, i: usize) -> f64 {
        let mut f = p.clone();
        let mut s = p.clone();
        let marg = p.marginal();
        let g = p.g();
        let pf: f64 = (1..p.m)
            .map(|k| {
                (0..g)
                    .map(|j| p.w[k * g + j] * if i >= k { p.rates[j] } else { p.q })
                    .sum::<f64>()
            })
            .sum();
        f.observe(i, Outcome::Fail);
        s.observe(i, Outcome::Pass);
        let h = -marg.iter().map(|&x| xlogx(x)).sum::<f64>();
        h - pf * f.entropy() - (1.0 - pf) * s.entropy()
    }

    #[test]
    fn mass_is_conserved() {
        let mut p = Posterior::new(50, 0.01, None);
        for (i, o) in [
            (25, Outcome::Pass),
            (40, Outcome::Fail),
            (30, Outcome::Pass),
            (35, Outcome::Fail),
        ] {
            p.observe(i, o);
            assert!((p.marginal().iter().sum::<f64>() - 1.0).abs() < 1e-9);
            assert_eq!(p.marginal()[0], 0.0);
        }
    }

    #[test]
    fn conclusive_fail_rules_out_later_culprits() {
        let mut p = Posterior::new(20, 0.0, None);
        p.observe(7, Outcome::Fail);
        let m = p.marginal();
        assert!(m[8..].iter().all(|&x| x == 0.0));
        assert!((m[1..=7].iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn passes_shift_mass_right_and_learn_the_rate() {
        let mut p = Posterior::new(20, 0.0, None);
        let before: f64 = p.marginal()[11..].iter().sum();
        p.observe(10, Outcome::Pass);
        assert!(p.marginal()[11..].iter().sum::<f64>() > before);
        let mut r = Posterior::new(20, 0.0, None);
        for _ in 0..10 {
            r.observe(19, Outcome::Pass);
        }
        r.observe(19, Outcome::Fail);
        assert!(r.rate_mean() < 0.25, "{}", r.rate_mean());
    }

    #[test]
    fn known_rate_collapses_the_grid() {
        let mut p = Posterior::new(10, 0.0, Some(0.3));
        p.observe(9, Outcome::Fail);
        assert!((p.rate_mean() - 0.3).abs() < 1e-12);
        p.observe(5, Outcome::Pass);
        let m = p.marginal();
        assert!((m[6] / m[5] - 1.0 / 0.7).abs() < 1e-9);
    }

    #[test]
    fn prefix_gain_matches_brute_force_and_is_non_negative() {
        let mut p = Posterior::new(30, 0.02, None);
        p.observe(15, Outcome::Pass);
        p.observe(22, Outcome::Fail);
        for (i, g) in p.gains().iter().enumerate() {
            assert!(*g >= 0.0);
            assert!(
                (g - brute_gain(&p, i)).abs() < 1e-9,
                "i={i}: {g} vs {}",
                brute_gain(&p, i)
            );
        }
    }

    #[test]
    fn impossible_evidence_resets_instead_of_nan() {
        let mut p = Posterior::new(5, 0.0, None);
        p.observe(0, Outcome::Fail);
        assert!(p.marginal().iter().all(|x| x.is_finite()));
        assert!((p.marginal().iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn skipped_commits_are_never_chosen() {
        let p = Posterior::new(9, 0.0, None);
        let first = p.choose(&[false; 9]).unwrap();
        let mut skip = [false; 9];
        skip[first] = true;
        assert_ne!(p.choose(&skip), Some(first));
    }
}
