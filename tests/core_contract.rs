//! Exercise the same public wire contract with and without framework adapters.

use actix_v2a::{PageParams, PageParamsError, Paginated, PaginationLinks};
use proptest::prelude::*;
use serde_json::json;

proptest! {
    #[test]
    fn public_page_contract(limit in prop_oneof![Just(None), Just(Some(0)), (1usize..=101).prop_map(Some), any::<usize>().prop_map(Some)]) {
        let result = PageParams::new(None, limit);
        if limit == Some(0) {
            prop_assert_eq!(result, Err(PageParamsError::InvalidLimit), "reject an explicit zero");
        } else {
            let expected = match limit {
                None => 20,
                Some(value @ 1..=100) => value,
                Some(_) => 100,
            };
            let params = result.map_err(|error| TestCaseError::fail(error.to_string()))?;
            let links = PaginationLinks::new("/users".to_owned(), None, None);
            let page = Paginated::new(vec![7], params.limit(), links);
            let actual = serde_json::to_value(page).map_err(|error| TestCaseError::fail(error.to_string()))?;
            prop_assert_eq!(actual, json!({
                "data": [7], "limit": expected, "links": {"self": "/users"}
            }), "the final page omits both navigation links");
        }
    }
}
