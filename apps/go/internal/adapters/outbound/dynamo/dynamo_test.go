package dynamo

import (
	"context"
	"errors"
	"slices"
	"testing"

	"github.com/aws/aws-sdk-go-v2/aws"
	"github.com/aws/aws-sdk-go-v2/service/dynamodb"
	"github.com/aws/aws-sdk-go-v2/service/dynamodb/types"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/domain"
)

func item(id, cat string, price int) map[string]types.AttributeValue {
	return map[string]types.AttributeValue{
		"id":          &types.AttributeValueMemberS{Value: id},
		"name":        &types.AttributeValueMemberS{Value: "Name " + id},
		"category":    &types.AttributeValueMemberS{Value: cat},
		"description": &types.AttributeValueMemberS{Value: "desc"},
		"tags":        &types.AttributeValueMemberL{Value: []types.AttributeValue{&types.AttributeValueMemberS{Value: "a"}, &types.AttributeValueMemberS{Value: "b"}}},
		"price_cents": &types.AttributeValueMemberN{Value: itoa(price)},
		"currency":    &types.AttributeValueMemberS{Value: "BRL"},
		"stock":       &types.AttributeValueMemberN{Value: "7"},
		"rating":      &types.AttributeValueMemberN{Value: "4.5"},
	}
}

func itoa(i int) string {
	return string(rune('0'+i/100%10)) + string(rune('0'+i/10%10)) + string(rune('0'+i%10))
}

type fake struct {
	pages      [][]map[string]types.AttributeValue
	scanCalls  int
	queryCalls int
	lastQuery  *dynamodb.QueryInput
	err        error
}

func (f *fake) GetItem(_ context.Context, in *dynamodb.GetItemInput, _ ...func(*dynamodb.Options)) (*dynamodb.GetItemOutput, error) {
	id := in.Key["id"].(*types.AttributeValueMemberS).Value
	if id == "p-1" {
		return &dynamodb.GetItemOutput{Item: item("p-1", "x", 123)}, nil
	}
	return &dynamodb.GetItemOutput{}, f.err
}

func (f *fake) page(i int) ([]map[string]types.AttributeValue, map[string]types.AttributeValue) {
	var next map[string]types.AttributeValue
	if i+1 < len(f.pages) {
		next = map[string]types.AttributeValue{"id": &types.AttributeValueMemberS{Value: itoa(i + 1)}}
	}
	return f.pages[i], next
}

func pageIndex(k map[string]types.AttributeValue) int {
	if k == nil {
		return 0
	}
	s := k["id"].(*types.AttributeValueMemberS).Value
	return int(s[2] - '0')
}

func (f *fake) Query(_ context.Context, in *dynamodb.QueryInput, _ ...func(*dynamodb.Options)) (*dynamodb.QueryOutput, error) {
	f.queryCalls++
	f.lastQuery = in
	items, next := f.page(pageIndex(in.ExclusiveStartKey))
	return &dynamodb.QueryOutput{Items: items, LastEvaluatedKey: next}, f.err
}

func (f *fake) Scan(_ context.Context, in *dynamodb.ScanInput, _ ...func(*dynamodb.Options)) (*dynamodb.ScanOutput, error) {
	f.scanCalls++
	if f.err != nil {
		return nil, f.err
	}
	items, next := f.page(pageIndex(in.ExclusiveStartKey))
	return &dynamodb.ScanOutput{Items: items, LastEvaluatedKey: next}, nil
}

func TestGetMapsItem(t *testing.T) {
	r := New(&fake{}, "tbl")
	p, err := r.Get(t.Context(), "p-1")
	if err != nil {
		t.Fatal(err)
	}
	want := domain.Product{ID: "p-1", Name: "Name p-1", Category: "x", Description: "desc", Tags: []string{"a", "b"},
		PriceCents: 123, Currency: "BRL", Stock: 7, Rating: 4.5}
	if p.ID != want.ID || p.PriceCents != want.PriceCents || p.Rating != want.Rating || !slices.Equal(p.Tags, want.Tags) || p.Stock != 7 || p.Description != "desc" {
		t.Fatalf("%+v", p)
	}
	if _, err := r.Get(t.Context(), "nope"); !errors.Is(err, domain.ErrNotFound) {
		t.Fatalf("err = %v", err)
	}
}

func TestScanPaginates(t *testing.T) {
	f := &fake{pages: [][]map[string]types.AttributeValue{
		{item("p-1", "x", 100), item("p-2", "y", 200)},
		{item("p-3", "x", 300)},
		{item("p-4", "z", 400)},
	}}
	ps, err := New(f, "tbl").Candidates(t.Context(), "")
	if err != nil {
		t.Fatal(err)
	}
	if len(ps) != 4 || f.scanCalls != 3 || f.queryCalls != 0 {
		t.Fatalf("got %d products, %d scans", len(ps), f.scanCalls)
	}
}

func TestQueryUsesGSI(t *testing.T) {
	f := &fake{pages: [][]map[string]types.AttributeValue{{item("p-1", "x", 100)}, {item("p-3", "x", 300)}}}
	ps, err := New(f, "tbl").Candidates(t.Context(), "x")
	if err != nil {
		t.Fatal(err)
	}
	if len(ps) != 2 || f.queryCalls != 2 || f.scanCalls != 0 {
		t.Fatalf("%d products, %d queries", len(ps), f.queryCalls)
	}
	if aws.ToString(f.lastQuery.IndexName) != CategoryIndex ||
		f.lastQuery.ExpressionAttributeValues[":c"].(*types.AttributeValueMemberS).Value != "x" {
		t.Fatalf("query input %+v", f.lastQuery)
	}
}

func TestScanError(t *testing.T) {
	f := &fake{pages: [][]map[string]types.AttributeValue{{}}, err: errors.New("throttled")}
	if _, err := New(f, "tbl").Candidates(t.Context(), ""); err == nil {
		t.Fatal("expected error")
	}
}
